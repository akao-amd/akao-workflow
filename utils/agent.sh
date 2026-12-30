#!/bin/bash
#
# agent.sh - All-in-one setup for Codex CLI, Claude Code, grok (Claude Code on xAI Grok)
# and gemini-neon (Claude Code on Google Gemini) via AMD LLM Gateway
#
# Combines https://github.com/akao-amd/codex (setup-codex-cli.sh) and
# https://github.com/akao-amd/claude-code (setup_claude_code.sh), and bootstraps
# nvm + Node.js when dependencies are missing.
#
# Usage:
#   ./agent.sh          # interactive prompts (where applicable)
#   ./agent.sh --yes    # non-interactive / auto-confirm
#   ./agent.sh --grok-only   # add or refresh grok beside an existing Claude Code
#   ./agent.sh --gemini-only # add or refresh gemini-neon beside an existing Claude Code
#   ./agent.sh --codex-only  # update Codex to @latest and its model catalog only
#

set -euo pipefail

SCRIPT_NAME="$(basename "${BASH_SOURCE[0]}")"
AUTO_YES=false
GROK_ONLY=false
GEMINI_ONLY=false
CODEX_ONLY=false
INSTALL_DIR="${AGENT_INSTALL_DIR:-$HOME}"
NVM_VERSION="${NVM_VERSION:-v0.40.3}"
NODE_VERSION="${NODE_VERSION:-22}"
# @anthropic-ai/claude-code requires Node 22+; NODE_VERSION defaults to 22.
# ensure_node's legacy checks still accept Node 18+; NODE_MIN_MAJOR is not yet used.
NODE_MIN_MAJOR=22
# grok: Claude Code speaks Anthropic /v1/messages, the gateway serves Grok only as OpenAI chat
# completions; a local LiteLLM proxy translates.  Pinned: a new release is a new proxy to vet.
GROK_HOME="${GROK_HOME:-$HOME/.local/share/grok-proxy}"
GROK_LITELLM_VERSION="${GROK_LITELLM_VERSION:-1.113.1}"
GROK_MODELS="4.7 4.6 4.3"
# gemini-neon: the gateway serves Gemini on VertexGen (Google generateContent); same venv as grok.
GEMINI_NEON_HOME="${GEMINI_NEON_HOME:-$HOME/.local/share/gemini-neon-proxy}"
GEMINI_NEON_MODELS="gemini-4-neon gemini-3.8-flash"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m'

print_info()    { echo -e "${BLUE}[INFO]${NC} $1"; }
print_success() { echo -e "${GREEN}[SUCCESS]${NC} $1"; }
print_warning() { echo -e "${YELLOW}[WARNING]${NC} $1"; }
print_error()   { echo -e "${RED}[ERROR]${NC} $1"; }

usage() {
    cat <<EOF
Usage: $SCRIPT_NAME [--yes|-y] [--grok-only|--gemini-only|--codex-only] [--help|-h]

Installs nvm/Node.js (if needed), Codex CLI, Claude Code, grok and gemini-neon for AMD LLM
Gateway.
--grok-only adds or refreshes only grok (a LiteLLM venv, its config and launcher) where
Claude Code is already installed.
--gemini-only does the same for gemini-neon (its config and launcher; grok's LiteLLM venv).
--codex-only updates only Codex to @latest and regenerates ~/.codex/model_catalog.json
from the new binary; it leaves Claude Code, configs, profiles and launchers as they are.

Environment variables:
  AGENT_INSTALL_DIR   npm install root (default: \$HOME)
  NVM_VERSION         nvm release tag (default: v0.40.3)
  NODE_VERSION        Node major version to install (default: 22, minimum 22)
  GROK_HOME           grok's proxy venv, config and log (default: ~/.local/share/grok-proxy)
  GROK_LITELLM_VERSION  LiteLLM release for both proxies (default: ${GROK_LITELLM_VERSION})
  GEMINI_NEON_HOME    gemini-neon's proxy config and log (default: ~/.local/share/gemini-neon-proxy)
EOF
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --yes|-y) AUTO_YES=true ;;
            --grok-only) GROK_ONLY=true ;;
            --gemini-only) GEMINI_ONLY=true ;;
            --codex-only) CODEX_ONLY=true ;;
            --help|-h) usage; exit 0 ;;
            *) print_error "Unknown option: $1"; usage; exit 1 ;;
        esac
        shift
    done
    if [[ "$GROK_ONLY$GEMINI_ONLY$CODEX_ONLY" == *true*true* ]]; then
        print_error "--grok-only, --gemini-only and --codex-only are exclusive"; exit 1
    fi
}

prompt_user() {
    local prompt_text="$1"
    local default_value="$2"
    local response

    if $AUTO_YES; then
        echo "$default_value"
        return
    fi

    if [[ ! -t 0 ]]; then
        echo "$default_value"
        return
    fi

    if [[ "$default_value" == "y" ]]; then
        echo -n "$prompt_text (Y/n): " >&2
    else
        echo -n "$prompt_text (y/N): " >&2
    fi

    read -r response
    if [[ -z "$response" ]]; then
        response="$default_value"
    fi
    echo "$response"
}

load_nvm() {
    export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
    if [[ -s "$NVM_DIR/nvm.sh" ]]; then
        # shellcheck disable=SC1091
        source "$NVM_DIR/nvm.sh"
        return 0
    fi
    return 1
}

node_major_version() {
    node --version 2>/dev/null | sed 's/^v//' | cut -d. -f1
}

install_nvm() {
    if load_nvm; then
        print_info "nvm already installed at $NVM_DIR"
        return 0
    fi

    print_info "Installing nvm ${NVM_VERSION}..."
    if ! command -v curl >/dev/null 2>&1; then
        print_error "curl is required to install nvm."
        exit 1
    fi

    export NVM_DIR="$HOME/.nvm"
    # shellcheck disable=SC1090
    curl -fsSL "https://raw.githubusercontent.com/nvm-sh/nvm/${NVM_VERSION}/install.sh" | bash

    if ! load_nvm; then
        print_error "nvm installation failed."
        exit 1
    fi
    print_success "nvm installed."
}

ensure_node() {
    print_info "Checking Node.js..."

    # Pandora module system (AMD internal environments)
    if ! command -v node >/dev/null 2>&1; then
        if [[ -f /tool/pandora64/etc/modules/INIT/bash ]]; then
            # shellcheck disable=SC1091
            source /tool/pandora64/etc/modules/INIT/bash
            module load node 2>/dev/null || true
        elif [[ -f /tool/pandora/etc/modules/INIT/bash ]]; then
            # shellcheck disable=SC1091
            source /tool/pandora/etc/modules/INIT/bash
            module load node 2>/dev/null || true
        fi
    fi

    load_nvm 2>/dev/null || true

    local major
    major="$(node_major_version || true)"
    if [[ -n "${major:-}" ]] && [[ "$major" -ge 18 ]] && command -v npm >/dev/null 2>&1; then
        print_success "Node.js $(node --version) and npm $(npm --version) are available."
        return 0
    fi

    install_nvm
    print_info "Installing Node.js ${NODE_VERSION} via nvm..."
    nvm install "$NODE_VERSION"
    nvm alias default "$NODE_VERSION" >/dev/null
    nvm use "$NODE_VERSION" >/dev/null

    if ! command -v node >/dev/null 2>&1 || ! command -v npm >/dev/null 2>&1; then
        print_error "Node.js/npm setup failed."
        exit 1
    fi

    major="$(node_major_version)"
    if [[ -z "${major:-}" ]] || [[ "$major" -lt 18 ]]; then
        print_error "Node.js 18+ is required. Found: $(node --version 2>/dev/null || echo 'none')"
        exit 1
    fi

    print_success "Node.js $(node --version) and npm $(npm --version) are ready."
}

setup_npm_project() {
    print_info "Preparing npm project in ${INSTALL_DIR}..."
    mkdir -p "$INSTALL_DIR"
    cd "$INSTALL_DIR"

    export NPM_CONFIG_PREFIX="${INSTALL_DIR}/.npm-global"
    export NPM_CONFIG_CACHE="${INSTALL_DIR}/.npm-cache"
    export NPM_CONFIG_USERCONFIG="${INSTALL_DIR}/.npmrc"
    mkdir -p .npm-global .npm-cache

    cat > .npmrc <<'EOF'
cache=.npm-cache
fund=false
audit=false
EOF

    if [[ ! -f package.json ]]; then
        cat > package.json <<'EOF'
{
  "name": "agent-tools",
  "version": "1.0.0",
  "description": "Codex CLI and Claude Code local installation",
  "private": true
}
EOF
    fi
}

install_packages() {
    print_info "Installing @openai/codex and @anthropic-ai/claude-code..."
    npm install --no-fund --no-audit @openai/codex@latest @anthropic-ai/claude-code@latest

    local codex_bin="${INSTALL_DIR}/node_modules/.bin/codex"
    local claude_bin="${INSTALL_DIR}/node_modules/.bin/claude"

    if [[ ! -x "$codex_bin" ]]; then
        print_error "Codex binary not found after installation."
        exit 1
    fi
    if [[ ! -x "$claude_bin" ]]; then
        print_error "Claude Code binary not found after installation."
        exit 1
    fi

    print_success "Packages installed under ${INSTALL_DIR}/node_modules"
}

# --codex-only: the catalog is extracted from the binary, so it is refreshed with it.
# Running codex processes keep their old binary until they restart.
update_codex() {
    ensure_node
    setup_npm_project
    local codex_bin="${INSTALL_DIR}/node_modules/.bin/codex" before
    before="$("$codex_bin" --version 2>/dev/null || echo none)"
    print_info "Updating @openai/codex (now: ${before})..."
    npm install --no-fund --no-audit @openai/codex@latest
    mkdir -p "$HOME/.codex"
    setup_codex_model_catalog
    print_success "Codex: ${before} -> $("$codex_bin" --version)"
    if [[ ! -x "$HOME/.local/bin/codex" ]]; then
        print_warning "No ~/.local/bin/codex launcher; run $SCRIPT_NAME without --codex-only."
    fi
}

setup_codex_model_catalog() {
    print_info "Writing Codex model catalog (Azure-compatible)..."

    # Azure OpenAI deployments (e.g. gpt-5-codex-2025-09-15) do not support
    # reasoning.context = "all_turns" which Codex sends when use_responses_lite
    # is true.  The built-in catalog lacks a "gpt-5-codex" slug, so Codex falls
    # back to generic metadata that enables use_responses_lite by default.
    # Providing an explicit catalog entry with use_responses_lite: false prevents
    # the BadRequest error.  See https://github.com/openai/codex/issues/31882
    #
    # Extract the installed binary's catalog and use gpt-5.5 as the preferred
    # donor for the custom gpt-5-codex and o3 entries. Disable use_responses_lite
    # for every model. Reading the catalog anew keeps metadata aligned with
    # Codex upgrades instead of maintaining a static copy.
    #
    # The custom entries also get supports_search_tool=false: the gpt-5-codex deployment
    # rejects the tool ("Tool 'tool_search' is not supported with
    # gpt-5-codex-2025-09-15"), while the gpt-6.x deployments accept it, so the
    # built-in entries retain their search-tool metadata.

    # npm installs the platform's package only: codex-linux-x64 or, on ARM64 (GB300), codex-linux-arm64.
    local npm_arch triple
    case "$(uname -m)" in
        aarch64|arm64) npm_arch=arm64; triple=aarch64-unknown-linux-musl ;;
        *)             npm_arch=x64;   triple=x86_64-unknown-linux-musl ;;
    esac
    local codex_bin="${INSTALL_DIR}/node_modules/@openai/codex-linux-${npm_arch}/vendor/${triple}/bin/codex"
    local catalog_file="$HOME/.codex/model_catalog.json"

    if [[ ! -f "$codex_bin" ]]; then
        print_warning "Codex binary not found at ${codex_bin}; skipping model catalog generation."
        return 1
    fi

    python3 - "$codex_bin" "$catalog_file" <<'PYEOF'
import copy, json, re, sys

binary_path, output_path = sys.argv[1], sys.argv[2]
with open(binary_path, "rb") as f:
    data = f.read()

# Locate the embedded {"models": [...]} JSON blob by finding the first slug.
first_slug = data.find(b'"slug":')
if first_slug < 0:
    sys.exit("cannot locate model catalog in binary")

# Walk backwards to find the opening { of the top-level object.
obj_start = data.rfind(b'{"models"', max(0, first_slug - 200), first_slug)
if obj_start < 0:
    obj_start = data.rfind(b'{ "models"', max(0, first_slug - 200), first_slug)
if obj_start < 0:
    # Broader fallback: find the nearest '{' before the '"models"' key.
    models_key = data.rfind(b'"models"', max(0, first_slug - 200), first_slug)
    if models_key >= 0:
        obj_start = data.rfind(b'{', max(0, models_key - 50), models_key)
if obj_start < 0:
    sys.exit("cannot find catalog object start")

# Find the matching closing '}'.
depth, i = 0, obj_start
while i < len(data):
    if data[i:i+1] == b'{': depth += 1
    elif data[i:i+1] == b'}':
        depth -= 1
        if depth == 0:
            break
    i += 1
blob = data[obj_start:i+1]

# The blob may contain literal \n inside JSON string values which are valid,
# but also real newlines from the binary padding. Parse with strict=False.
try:
    catalog = json.loads(blob, strict=False)
except json.JSONDecodeError:
    sys.exit("failed to parse embedded catalog JSON")

models = catalog.get("models", [])
if not models:
    sys.exit("embedded catalog has no models")

# Find the best donor model (prefer gpt-5.5, fall back to any with
# use_responses_lite=false).
donor = None
for m in models:
    if m.get("slug") == "gpt-5.5":
        donor = m
        break
if donor is None:
    for m in models:
        if not m.get("use_responses_lite", True):
            donor = m
            break
if donor is None:
    donor = models[0]

# Clone and patch for gpt-5-codex.
codex_entry = copy.deepcopy(donor)
codex_entry["slug"] = "gpt-5-codex"
codex_entry["display_name"] = "GPT-5-Codex (Azure)"
codex_entry["description"] = "GPT-5-Codex via AMD LLM Gateway (Azure OpenAI)."
codex_entry["use_responses_lite"] = False
codex_entry["supports_search_tool"] = False
codex_entry["tool_mode"] = None
codex_entry["multi_agent_version"] = None
codex_entry["visibility"] = "list"
codex_entry["upgrade"] = None
codex_entry["priority"] = 1
codex_entry["max_context_window"] = 1000000

# Clone and patch for o3.
o3_entry = copy.deepcopy(donor)
o3_entry["slug"] = "o3"
o3_entry["display_name"] = "o3 (Azure)"
o3_entry["description"] = "o3 reasoning model via AMD LLM Gateway."
o3_entry["use_responses_lite"] = False
o3_entry["supports_search_tool"] = False
o3_entry["tool_mode"] = None
# The o3 deployment rejects freeform ("custom") tools: Invalid value: 'custom'.
o3_entry["apply_patch_tool_type"] = None
o3_entry["multi_agent_version"] = None
o3_entry["visibility"] = "list"
o3_entry["upgrade"] = None
o3_entry["priority"] = 10
o3_entry["context_window"] = 200000
o3_entry["max_context_window"] = 200000
o3_entry["support_verbosity"] = False

# Also patch all existing models to disable use_responses_lite for Azure.
for m in models:
    m["use_responses_lite"] = False
    m["multi_agent_version"] = None

# Prepend our custom entries; keep originals so built-in slugs still resolve.
catalog["models"] = [codex_entry, o3_entry] + models

with open(output_path, "w") as f:
    json.dump(catalog, f, indent=2)
    f.write("\n")

print(f"wrote {output_path} with {len(catalog['models'])} models")
PYEOF

    if [[ $? -ne 0 ]]; then
        print_error "Failed to generate model catalog."
        return 1
    fi

    print_success "Model catalog: $catalog_file"
}

setup_codex_config() {
    print_info "Writing Codex configuration..."
    mkdir -p "$HOME/.codex"

    setup_codex_model_catalog

    cat > "$HOME/.codex/config.toml" <<'EOF'
# Codex CLI Configuration for AMD LLM Gateway
#
# The gateway routes by URL path: https://llm-api.amd.com/openai/<deployment>
# always serves <deployment>. Each model needs its own provider, and `model`
# must equal the last path segment of its provider's base_url; otherwise codex
# offers tools meant for another model (e.g. picking gpt-6.1-sol with /model on
# the gpt-5-codex provider breaks every shell command). Switch with --profile;
# `-m gpt-6.2-sol` alone still reaches the gpt-6.1-sol deployment (12-10).
#
# No login shells: the user's ~/.bash_profile clears ~/.aiter ~/.cache ~/.triton
# ~/.flydsl, which other agents and servers use (CLAUDE.md, "Shells").
allow_login_shell = false

model = "gpt-6.1-sol"
model_provider = "gpt61sol_gateway"
model_reasoning_effort = "medium"
model_catalog_json = "~/.codex/model_catalog.json"

[model_providers.gpt61sol_gateway]
name = "AMD LLM Gateway - GPT-6.1-Sol"
base_url = "https://llm-api.amd.com/openai/gpt-6.1-sol"
wire_api = "responses"
query_params = { api-version = "2025-04-01-preview" }
env_http_headers = { "Ocp-Apim-Subscription-Key" = "AMD_LLM_API_KEY" }

[model_providers.gpt62sol_gateway]
name = "AMD LLM Gateway - GPT-6.2-Sol"
base_url = "https://llm-api.amd.com/openai/gpt-6.2-sol"
wire_api = "responses"
query_params = { api-version = "2025-04-01-preview" }
env_http_headers = { "Ocp-Apim-Subscription-Key" = "AMD_LLM_API_KEY" }

[model_providers.gpt63astra_gateway]
name = "AMD LLM Gateway - GPT-6.3-Astra"
base_url = "https://llm-api.amd.com/openai/gpt-6.3-astra"
wire_api = "responses"
query_params = { api-version = "2025-04-01-preview" }
env_http_headers = { "Ocp-Apim-Subscription-Key" = "AMD_LLM_API_KEY" }

# o3 is being retired on the gateway (announced for 2026-10-15).

[model_providers.amd_gateway]
name = "AMD LLM Gateway"
base_url = "https://llm-api.amd.com/openai/o3"
wire_api = "responses"
query_params = { api-version = "2025-04-01-preview" }
env_http_headers = { "Ocp-Apim-Subscription-Key" = "AMD_LLM_API_KEY" }

[model_providers.babel_gateway]
name = "Babel Local Gateway"
base_url = "http://localhost:5000/v1"
wire_api = "responses"

[model_providers.gpt5_gateway]
name = "AMD LLM Gateway - GPT-5"
base_url = "https://llm-api.amd.com/openai/gpt-5-codex"
wire_api = "responses"
query_params = { api-version = "2025-04-01-preview" }
env_http_headers = { "Ocp-Apim-Subscription-Key" = "AMD_LLM_API_KEY" }

# Profiles live in ~/.codex/<name>.config.toml (Codex 0.134+); a [profiles.<name>]
# table here makes `codex --profile <name>` refuse to start.
EOF

    local name model provider
    while read -r name model provider; do
        cat > "$HOME/.codex/${name}.config.toml" <<EOF
# codex --profile ${name}  (overlays ~/.codex/config.toml; written by ${SCRIPT_NAME})
model = "${model}"
model_provider = "${provider}"
EOF
    done <<'EOF'
gpt61sol gpt-6.1-sol gpt61sol_gateway
gpt62sol gpt-6.2-sol gpt62sol_gateway
gpt63astra gpt-6.3-astra gpt63astra_gateway
gpt5 gpt-5-codex gpt5_gateway
o3 o3 amd_gateway
claude Claude-Sonnet-4 babel_gateway
gemini gemini-2.5-pro babel_gateway
EOF

    print_success "Codex config: $HOME/.codex/config.toml, profiles: ~/.codex/{gpt61sol,gpt62sol,gpt63astra,gpt5,o3,claude,gemini}.config.toml"
}

setup_claude_config() {
    print_info "Configuring Claude Code onboarding bypass..."
    # node, not jq: ensure_node has run, while jq would need the package manager, which some
    # images cannot reach (the GB300 trays block port 80, where their containers' apt goes).
    local claude_config="$HOME/.claude.json"
    node - "$claude_config" <<'JSEOF'
const fs = require('fs');
const path = process.argv[2];
const c = fs.existsSync(path) ? JSON.parse(fs.readFileSync(path, 'utf8')) : {};
const r = c.customApiKeyResponses || {};
c.hasCompletedOnboarding = true;
c.customApiKeyResponses = {
  ...r,
  approved: [...new Set([...(r.approved || []), 'dummy'])].sort(),
  rejected: r.rejected || [],
};
fs.writeFileSync(path + '.tmp', JSON.stringify(c, null, 2) + '\n');
fs.renameSync(path + '.tmp', path);
JSEOF

    print_success "Claude config: $claude_config"
}

create_launchers() {
    print_info "Creating launchers in ~/.local/bin..."
    local bin_dir="$HOME/.local/bin"
    local codex_bin="${INSTALL_DIR}/node_modules/.bin/codex"
    local claude_bin="${INSTALL_DIR}/node_modules/.bin/claude"
    mkdir -p "$bin_dir"

    cat > "${bin_dir}/codex" <<EOF
#!/bin/bash
set -euo pipefail
export NVM_DIR="\${NVM_DIR:-\$HOME/.nvm}"
if [[ -s "\$NVM_DIR/nvm.sh" ]]; then
  # shellcheck disable=SC1091
  source "\$NVM_DIR/nvm.sh"
  nvm use ${NODE_VERSION} >/dev/null 2>&1 || true
fi
if [[ -z "\${AMD_LLM_API_KEY:-}" ]]; then
  echo "Error: AMD_LLM_API_KEY is not set."
  echo "Set it with: export AMD_LLM_API_KEY='your-api-key-here'"
  exit 1
fi
exec "${codex_bin}" "\$@"
EOF

    cat > "${bin_dir}/claude" <<EOF
#!/bin/bash
set -euo pipefail
export NVM_DIR="\${NVM_DIR:-\$HOME/.nvm}"
if [[ -s "\$NVM_DIR/nvm.sh" ]]; then
  # shellcheck disable=SC1091
  source "\$NVM_DIR/nvm.sh"
  nvm use ${NODE_VERSION} >/dev/null 2>&1 || true
fi
export ANTHROPIC_API_KEY="dummy"
export ANTHROPIC_BASE_URL="https://llm-api.amd.com/Anthropic"
export ANTHROPIC_CUSTOM_HEADERS="Ocp-Apim-Subscription-Key: \${AMD_LLM_API_KEY:-}"
export ANTHROPIC_MODEL="\${ANTHROPIC_MODEL:-claude-opus-5.5}"
export ANTHROPIC_DEFAULT_SONNET_MODEL="claude-sonnet-4.5"
export ANTHROPIC_DEFAULT_OPUS_MODEL="claude-opus-5.5"
export ANTHROPIC_DEFAULT_HAIKU_MODEL="claude-3.5"
export ANTHROPIC_SMALL_FAST_MODEL="claude-3.5"
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
if [[ -z "\${AMD_LLM_API_KEY:-}" ]]; then
  echo "Error: AMD_LLM_API_KEY is not set."
  echo "Set it with: export AMD_LLM_API_KEY='your-api-key-here'"
  exit 1
fi
exec "${claude_bin}" "\$@"
EOF

    chmod +x "${bin_dir}/codex" "${bin_dir}/claude"
    print_success "Launchers: ${bin_dir}/codex, ${bin_dir}/claude"
}

# Claude Code on a non-Claude gateway model: grok (xAI Grok) and gemini-neon (Google Gemini).
# Claude Code speaks Anthropic /v1/messages; each launcher starts its own LiteLLM proxy on
# 127.0.0.1 that translates to the gateway's API for its model.  Both proxies run from one
# pinned LiteLLM venv, $GROK_HOME/venv (about 1 GB).  Best effort: a failure warns and leaves
# codex and claude installed.

# Auto mode for these launchers.  Claude Code checks auto-mode actions on Anthropic's server,
# attached to the model request; Grok's and Gemini's requests never reach it, so every Bash call
# would stop at "Auto mode can't check actions".  Claude Code's sandbox (bubblewrap + socat) runs
# Bash contained instead (writes only in the working folders, network only to listed domains),
# and autoAllowBashIfSandboxed lets most of those calls run without the check.  Package downloads
# (for example `pip download`) and anything that leaves the sandbox still need the check and
# still ask (tested 12-10, /2026/ww50/controller/001_grok_auto).  Not GitHub by default:
# GH_TOKEN is in the environment, so an allowed github.com would let a sandboxed `git push`
# run unchecked.
# settings.json is written only when missing, so a widened domain list survives a refresh.
setup_proxy_sandbox() {   # <launcher name> <its home>
    local name="$1" home="$2"
    if ! command -v bwrap >/dev/null 2>&1 || ! command -v socat >/dev/null 2>&1; then
        local sudo=""
        [[ $(id -u) -eq 0 ]] || sudo="sudo -n"
        print_info "Installing bubblewrap and socat for ${name}'s sandbox..."
        if ! { $sudo apt-get install -y -qq bubblewrap socat >/dev/null 2>&1 ||
               { $sudo apt-get update -qq >/dev/null 2>&1 &&
                 $sudo apt-get install -y -qq bubblewrap socat >/dev/null 2>&1; }; }; then
            print_warning "${name}: bubblewrap/socat not installed; ${name} runs without its sandbox, and auto mode stops at each Bash call."
        fi
    fi
    local settings="$home/settings.json"
    if [[ ! -f "$settings" ]]; then
        cat > "$settings" <<'EOF'
{
  "permissions": { "defaultMode": "auto" },
  "sandbox": {
    "enabled": true,
    "autoAllowBashIfSandboxed": true,
    "network": { "allowedDomains": ["pypi.org", "files.pythonhosted.org"] }
  }
}
EOF
        print_success "${name} sandbox settings: $settings"
    else
        print_info "${name} sandbox settings kept: $settings (delete it to regenerate)"
    fi
}

# The shared LiteLLM venv, $GROK_HOME/venv, at GROK_LITELLM_VERSION.  <launcher name> <setup flag>
setup_proxy_venv() {
    local name="$1" flag="$2" venv="$GROK_HOME/venv" claude_bin="${INSTALL_DIR}/node_modules/.bin/claude"
    if [[ ! -x "$claude_bin" ]]; then
        print_warning "${name} skipped: Claude Code is not installed at $claude_bin (run without ${flag})."
        return 1
    fi
    if ! command -v python3 >/dev/null 2>&1; then
        print_warning "${name} skipped: python3 is required for its LiteLLM proxy."
        return 1
    fi
    mkdir -p "$GROK_HOME"
    if [[ ! -x "$venv/bin/python" ]] && ! python3 -m venv "$venv"; then
        print_warning "${name} skipped: python3 -m venv failed (install python3-venv)."
        rm -rf "$venv"
        return 1
    fi
    local have
    # pip show exits 1 when litellm is absent; under pipefail that would end the script.
    have="$("$venv/bin/python" -m pip show litellm 2>/dev/null | sed -n 's/^Version: //p' || true)"
    if [[ "$have" != "$GROK_LITELLM_VERSION" ]]; then
        print_info "Installing litellm[proxy]==${GROK_LITELLM_VERSION} into $venv..."
        if ! "$venv/bin/python" -m pip install -q --disable-pip-version-check \
                "litellm[proxy]==${GROK_LITELLM_VERSION}"; then
            print_warning "${name} skipped: installing LiteLLM failed."
            return 1
        fi
    fi
}

# Writes ~/.local/bin/<name>.  Arguments: name, environment prefix (<V>_HOME, <V>_PROXY_PORT,
# <V>_MODEL), home directory under ~/.local/share, port, default model, small model, the venv
# as the launcher spells it, setup flag, header comment, context-window lines.
write_proxy_launcher() {
    local name="$1" v="$2" dir="$3" port="$4" model="$5" small="$6" venv="$7" flag="$8"
    local header="$9" context="${10}" claude_bin="${INSTALL_DIR}/node_modules/.bin/claude"
    local bin_dir="$HOME/.local/bin" launcher
    mkdir -p "$bin_dir"
    # Quoted heredoc; the @...@ tokens are filled in below, header and context first.
    launcher="$(cat <<'EOF'
#!/bin/bash
@HEADER@
set -euo pipefail
@V@_HOME=${@V@_HOME:-$HOME/.local/share/@DIR@}
PORT=${@V@_PROXY_PORT:-@PORT@}
URL="http://127.0.0.1:$PORT"
PIDFILE="$@V@_HOME/proxy.pid"
KEYFILE="$@V@_HOME/master_key"   # private local proxy key (0600), not the gateway key

if [[ "${1:-}" == --stop-proxy ]]; then
  if [[ -s "$PIDFILE" ]] && kill "$(cat "$PIDFILE")" 2>/dev/null; then echo "proxy stopped"; else echo "proxy not running"; fi
  rm -f "$PIDFILE"; exit 0
fi

if [[ -z "${AMD_LLM_API_KEY:-}" ]]; then
  echo "Error: AMD_LLM_API_KEY is not set."
  echo "Set it with: export AMD_LLM_API_KEY='your-api-key-here'"
  exit 1
fi

export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
if [[ -s "$NVM_DIR/nvm.sh" ]]; then
  # shellcheck disable=SC1091
  source "$NVM_DIR/nvm.sh"
  nvm use @NODE_VERSION@ >/dev/null 2>&1 || true
fi
# GB300 trays reach the gateway through the console (agent_greenhouse.sh route); the proxy
# inherits HTTPS_PROXY, while NO_PROXY keeps Claude Code's calls to 127.0.0.1 direct.
if [[ -f "$HOME/.local/bin/amd-gateway-route" ]]; then
  # shellcheck disable=SC1091
  source "$HOME/.local/bin/amd-gateway-route"
fi

if [[ ! -s "$KEYFILE" ]]; then
  (umask 077; echo "sk-$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')" > "$KEYFILE")
fi
alive() { curl -fsS -m 3 -o /dev/null "$URL/health/liveliness" 2>/dev/null; }
if ! alive; then
  exec 9>"$@V@_HOME/start.lock"
  flock 9   # concurrent launches start one proxy
  if ! alive; then
    [[ -x "@VENV@/bin/litellm" ]] || { echo "Error: LiteLLM missing at @VENV@; run agent.sh @FLAG@" >&2; exit 1; }
    echo "@NAME@: starting LiteLLM proxy on $URL (log: $@V@_HOME/proxy.log)" >&2
    # setsid: the proxy outlives this session; it reads AMD_LLM_API_KEY from its environment.
    LITELLM_MASTER_KEY="$(cat "$KEYFILE")" setsid "@VENV@/bin/litellm" \
      --config "$@V@_HOME/config.yaml" --host 127.0.0.1 --port "$PORT" \
      >>"$@V@_HOME/proxy.log" 2>&1 < /dev/null 9>&- &
    echo $! > "$PIDFILE"
    for _ in $(seq 60); do alive && break; sleep 1; done
    alive || { echo "Error: proxy did not come up; see $@V@_HOME/proxy.log" >&2; exit 1; }
  fi
  exec 9>&-
fi

MODEL=${@V@_MODEL:-@MODEL@}
# Override, not default: a parent Claude session exports its own ANTHROPIC_* values.
# A bearer token, not ANTHROPIC_API_KEY, so Claude Code does not ask to approve a custom key.
unset ANTHROPIC_CUSTOM_HEADERS ANTHROPIC_API_KEY
export ANTHROPIC_BASE_URL="$URL"
export ANTHROPIC_AUTH_TOKEN="$(cat "$KEYFILE")"   # the proxy holds the gateway key
export ANTHROPIC_MODEL="$MODEL"
export ANTHROPIC_DEFAULT_OPUS_MODEL="$MODEL"
export ANTHROPIC_DEFAULT_SONNET_MODEL="$MODEL"
export ANTHROPIC_DEFAULT_HAIKU_MODEL="@SMALL@"
export ANTHROPIC_SMALL_FAST_MODEL="@SMALL@"
export CLAUDE_CODE_SUBAGENT_MODEL="$MODEL"
export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
@CONTEXT@
exec "@CLAUDE_BIN@" --settings "$@V@_HOME/settings.json" "$@"
EOF
)"
    # Quoted replacements: bash 5.2's patsub_replacement would otherwise expand '&'.
    launcher="${launcher//@HEADER@/"$header"}"
    launcher="${launcher//@CONTEXT@/"$context"}"
    launcher="${launcher//@V@/"$v"}"
    launcher="${launcher//@DIR@/"$dir"}"
    launcher="${launcher//@PORT@/"$port"}"
    launcher="${launcher//@VENV@/"$venv"}"
    launcher="${launcher//@FLAG@/"$flag"}"
    launcher="${launcher//@NAME@/"$name"}"
    launcher="${launcher//@MODEL@/"$model"}"
    launcher="${launcher//@SMALL@/"$small"}"
    launcher="${launcher//@NODE_VERSION@/"$NODE_VERSION"}"
    launcher="${launcher//@CLAUDE_BIN@/"$claude_bin"}"
    printf '%s\n' "$launcher" > "${bin_dir}/${name}"
    chmod +x "${bin_dir}/${name}"
}

# grok = Claude Code on xAI Grok.  The gateway serves Grok only as OpenAI chat completions
# (its Anthropic endpoint answers api_not_supported).
setup_grok() {
    print_info "Setting up grok (Claude Code on Grok via a local LiteLLM proxy)..."
    setup_proxy_venv grok --grok-only || return 1

    # No secret here: LiteLLM reads os.environ/AMD_LLM_API_KEY when the proxy starts.
    # The gateway accepts only Ocp-Apim-Subscription-Key (Bearer and api-key get 401), and
    # serves Grok on chat completions only, not on the Responses API LiteLLM would pick.
    {
        echo "# LiteLLM proxy for ~/.local/bin/grok - written by ${SCRIPT_NAME}."
        echo "# Anthropic /v1/messages -> AMD LLM Gateway OpenAI chat completions (Grok)."
        echo "model_list:"
        local m
        for m in $GROK_MODELS; do
            cat <<EOF
  - model_name: grok-${m}
    litellm_params:
      model: openai/Grok-${m}
      api_base: https://llm-api.amd.com/openai
      api_key: os.environ/AMD_LLM_API_KEY
      extra_headers: {Ocp-Apim-Subscription-Key: os.environ/AMD_LLM_API_KEY}
EOF
        done
        cat <<'EOF'
litellm_settings:
  drop_params: true
  use_chat_completions_url_for_anthropic_messages: true
EOF
    } > "$GROK_HOME/config.yaml"

    setup_proxy_sandbox grok "$GROK_HOME"

    local header context
    header="$(cat <<'EOF'
# grok - Claude Code on xAI Grok via the AMD LLM Gateway (written by agent.sh).
# The gateway serves Grok only as OpenAI chat completions, so a local LiteLLM proxy
# (127.0.0.1:$GROK_PROXY_PORT) translates Claude Code's Anthropic /v1/messages calls.
# The proxy starts on first use and keeps running; its log is $GROK_HOME/proxy.log.
#   grok [claude args...]          Grok 4.7 (default)
#   GROK_MODEL=grok-4.3 grok       another model: grok-4.7, grok-4.6 (vision), grok-4.3
#   grok --stop-proxy              stop the background proxy
# It starts in auto mode with Claude Code's sandbox ($GROK_HOME/settings.json): sandboxed Bash
# runs without asking; actions outside the sandbox still stop, as auto mode's check is server-side.
EOF
)"
    context="$(cat <<'EOF'
# Claude Code does not know Grok's window (it would assume 200K); gateway values.
case "$MODEL" in
  grok-4.7) export CLAUDE_CODE_MAX_CONTEXT_TOKENS=500000 ;;
  grok-4.6) export CLAUDE_CODE_MAX_CONTEXT_TOKENS=200000 ;;
  grok-4.3) export CLAUDE_CODE_MAX_CONTEXT_TOKENS=1000000 ;;
esac
EOF
)"
    write_proxy_launcher grok GROK grok-proxy 4141 grok-4.7 grok-4.3 '$GROK_HOME/venv' \
        --grok-only "$header" "$context"
    print_success "grok: $HOME/.local/bin/grok (proxy venv, config and log in $GROK_HOME)"
}

# gemini-neon = Claude Code on Google Gemini.  The gateway serves Gemini only on its VertexGen
# path, in Google's generateContent format: not in /openai/models, and with no model list of
# its own (names probed 12-27).  Its own proxy home and port; the venv is grok's.
setup_gemini_neon() {
    print_info "Setting up gemini-neon (Claude Code on Gemini via a local LiteLLM proxy)..."
    setup_proxy_venv gemini-neon --gemini-only || return 1
    mkdir -p "$GEMINI_NEON_HOME"

    # No secret here: LiteLLM reads os.environ/AMD_LLM_API_KEY when the proxy starts.  Its
    # gemini provider calls <api_base>/models/<model>:generateContent and also sends the key as
    # x-goog-api-key, to the same gateway host; the gateway authenticates the Ocp-Apim header.
    {
        echo "# LiteLLM proxy for ~/.local/bin/gemini-neon - written by ${SCRIPT_NAME}."
        echo "# Anthropic /v1/messages -> AMD LLM Gateway VertexGen generateContent (Gemini)."
        echo "model_list:"
        local m
        for m in $GEMINI_NEON_MODELS; do
            cat <<EOF
  - model_name: ${m}
    litellm_params:
      model: gemini/${m}
      api_base: https://llm-api.amd.com/VertexGen/v1
      api_key: os.environ/AMD_LLM_API_KEY
      extra_headers: {Ocp-Apim-Subscription-Key: os.environ/AMD_LLM_API_KEY}
EOF
        done
        cat <<'EOF'
litellm_settings:
  drop_params: true
EOF
    } > "$GEMINI_NEON_HOME/config.yaml"

    setup_proxy_sandbox gemini-neon "$GEMINI_NEON_HOME"

    local header context
    header="$(cat <<'EOF'
# gemini-neon - Claude Code on Google Gemini via the AMD LLM Gateway (written by agent.sh).
# The gateway serves Gemini only on its VertexGen path (Google's generateContent), so a local
# LiteLLM proxy (127.0.0.1:$GEMINI_NEON_PROXY_PORT) translates Claude Code's Anthropic calls.
# The proxy starts on first use and keeps running; its log is $GEMINI_NEON_HOME/proxy.log.
#   gemini-neon [claude args...]                     Gemini 4 Neon (default)
#   GEMINI_NEON_MODEL=gemini-3.8-flash gemini-neon   Gemini 3.8 Flash
#   gemini-neon --stop-proxy                         stop the background proxy
# It starts in auto mode with Claude Code's sandbox ($GEMINI_NEON_HOME/settings.json): sandboxed
# Bash runs without asking; actions outside the sandbox still stop, as auto mode's check is server-side.
EOF
)"
    context="$(cat <<'EOF'
# Claude Code does not know Gemini's window; both reject input over 1,048,576 tokens (12-27).
case "$MODEL" in
  gemini-4-neon|gemini-3.8-flash) export CLAUDE_CODE_MAX_CONTEXT_TOKENS=1000000 ;;
esac
EOF
)"
    write_proxy_launcher gemini-neon GEMINI_NEON gemini-neon-proxy 4142 gemini-4-neon gemini-3.8-flash \
        '${GROK_HOME:-$HOME/.local/share/grok-proxy}/venv' --gemini-only "$header" "$context"
    print_success "gemini-neon: $HOME/.local/bin/gemini-neon (config and log in $GEMINI_NEON_HOME, venv in $GROK_HOME)"
}

append_line_if_missing() {
    local file="$1"
    local pattern="$2"
    local line="$3"
    local label="$4"

    [[ -f "$file" ]] || touch "$file"
    if ! grep -qF "$pattern" "$file"; then
        {
            echo ""
            echo "# ${label} - added by ${SCRIPT_NAME}"
            echo "$line"
        } >> "$file"
        print_success "Updated $file"
    else
        print_info "Already present in $file: $pattern"
    fi
}

setup_shell_integration() {
    local add_shell
    add_shell="$(prompt_user "Update shell startup files (~/.bashrc, ~/.profile)?" "y")"
    if [[ "$add_shell" != "y" && "$add_shell" != "Y" && "$add_shell" != "yes" && "$add_shell" != "" ]]; then
        print_warning "Skipped shell integration."
        return
    fi

    local nvm_block='export NVM_DIR="$HOME/.nvm"
[ -s "$NVM_DIR/nvm.sh" ] && \. "$NVM_DIR/nvm.sh"
[ -s "$NVM_DIR/bash_completion" ] && \. "$NVM_DIR/bash_completion"'

    for rc in "$HOME/.bashrc" "$HOME/.profile" "$HOME/.bash_profile"; do
        append_line_if_missing "$rc" 'NVM_DIR="$HOME/.nvm"' "$nvm_block" "nvm"
        append_line_if_missing "$rc" '$HOME/.local/bin' 'export PATH="$HOME/.local/bin:$PATH"' "agent tools PATH"
        append_line_if_missing "$rc" 'AMD_LLM_API_KEY' 'export AMD_LLM_API_KEY="your-api-key-here"  # replace with your key' "AMD LLM API key"
    done

    for rc in "$HOME/.cshrc" "$HOME/.tcshrc"; do
        [[ -f "$rc" ]] || continue
        append_line_if_missing "$rc" 'AMD_LLM_API_KEY' 'setenv AMD_LLM_API_KEY "your-api-key-here"' "AMD LLM API key"
        append_line_if_missing "$rc" '.local/bin' 'set path = ($HOME/.local/bin $path)' "agent tools PATH"
    done
}

print_banner() {
    cat <<'EOF'

   ___    ______ ______  __
  / _ |  / ___// __/ / / / /
 / __ | / /__ / _// /_/ / /__
/_/ |_| \___/___/\____/____/
        AMD LLM Gateway Agent Setup
============================================================
EOF
}

print_summary() {
    cat <<EOF

Setup complete.

Install directory : ${INSTALL_DIR}
Codex config      : ~/.codex/config.toml
Claude config     : ~/.claude.json
Launchers         : ~/.local/bin/codex, ~/.local/bin/claude, ~/.local/bin/grok, ~/.local/bin/gemini-neon
grok proxy        : ${GROK_HOME} (LiteLLM ${GROK_LITELLM_VERSION}, 127.0.0.1:4141)
gemini-neon proxy : ${GEMINI_NEON_HOME} (grok's venv, 127.0.0.1:4142)

Required:
  export AMD_LLM_API_KEY='your-api-key-here'

Sample commands:
  codex
  codex --profile gpt63astra
  codex --profile gpt5
  codex --profile o3
  claude
  claude -p 'summarize this repo'
  grok                          # Claude Code on Grok 4.7
  GROK_MODEL=grok-4.3 grok      # or grok-4.6 (image input)
  gemini-neon                   # Claude Code on Gemini 4 Neon
  GEMINI_NEON_MODEL=gemini-3.8-flash gemini-neon

Codex profiles:
  gpt61sol (default), gpt62sol, gpt63astra, gpt5, o3, claude (Babel @ localhost:5000), gemini (Babel)
  Switch models with --profile, not /model: each gateway model has its own URL.
  After editing ~/.codex by hand: codex app-server daemon restart, then restart codex.

Next steps:
  1. Set AMD_LLM_API_KEY in your shell startup file
  2. source ~/.bashrc  (or restart shell)
  3. codex --help && claude --help
EOF
}

main() {
    parse_args "$@"
    if $GROK_ONLY; then
        setup_grok
        return
    fi
    if $GEMINI_ONLY; then
        setup_gemini_neon
        return
    fi
    if $CODEX_ONLY; then
        update_codex
        return
    fi
    print_banner

    print_info "Install directory: ${INSTALL_DIR}"
    if ! $AUTO_YES && [[ -t 0 ]]; then
        local confirm
        confirm="$(prompt_user "Proceed with installation?" "y")"
        if [[ "$confirm" != "y" && "$confirm" != "Y" && "$confirm" != "yes" && "$confirm" != "" ]]; then
            print_info "Cancelled."
            exit 0
        fi
    fi

    ensure_node
    setup_npm_project
    install_packages
    setup_codex_config
    setup_claude_config
    create_launchers
    setup_grok || print_warning "grok is not installed; codex and claude are unaffected."
    setup_gemini_neon || print_warning "gemini-neon is not installed; codex and claude are unaffected."
    setup_shell_integration
    print_summary
}

# Sourcing defines the functions without installing anything.
if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
