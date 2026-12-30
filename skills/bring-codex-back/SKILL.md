---
name: bring-codex-back
description: Diagnoses and repairs Codex CLI shell failures and AMD LLM Gateway model switches. Use to fix empty ls/cat output, Script error SyntaxError, unsupported tool_search errors, model/provider deployment mismatches, stale app-server daemon config, or a request to unblock or bring back a Codex session or use a newer model. Covers read-only diagnosis, deployment probes, targeted config/catalog fixes, daemon/TUI restart, and tmux verification.
metadata:
  author: akao
  version: "1.0.0"
  category: development
  tags: ["codex", "tmux", "llm-gateway", "troubleshooting"]
compatibility:
  universal: true
---

# bring-codex-back

This installation uses the AMD LLM Gateway (Azure OpenAI), not OpenAI's backend.
Shell failures can come from the offered catalog tools, the deployment selected
by the provider URL, or config/catalog state loaded by the app-server daemon.
**Match model to the provider URL's final path segment.** The name alone does
not switch the served deployment; hand edits need a daemon/TUI reload.

Follow [roles](../../CLAUDE.md#the-roles), [credentials](../../CLAUDE.md#credentials)
and the intended pane's ownership rules. Recovery grants no control of another
session. agent.sh's default is gpt-6.1-sol (engineer launches: the controller skill's rule); use the selected profile's deployment,
not an old availability list.

## Symptoms → cause

| What you see | Cause |
|---|---|
| Empty shell output, `Script error: SyntaxError`, `Script completed ... Output:` with no output, or repeated `exec {"cmd":"ls"}` | A `tool_mode: "code_mode_only"` model name (`gpt-5.6-sol`, `gpt-6.1-sol`) points at `/gpt-5-codex`. Codex offers JavaScript `exec`; gpt-5-codex submits `{"cmd":"ls"}` as JavaScript. Match model and provider (2a). |
| Same failure after `/model <newer model>` | `/model` saves only the name in `config.toml`; it leaves the provider URL unchanged. Select a provider for that deployment (2a). |
| `BadRequest ... Tool 'tool_search' is not supported with gpt-5-codex-2025-09-15` | gpt-5-codex rejects `supports_search_tool: true`; gpt-6.x accepts it. Disable search only for gpt-5-codex (2b). Renaming it to `*-sol` instead causes the first failure. |
| `--profile X cannot be used while config.toml contains legacy ... [profiles.X]` | Move profiles to `~/.codex/X.config.toml` (2a). |
| `Error loading config.toml: wire_api = "chat" is no longer supported` | Set `wire_api = "responses"` on that provider. |
| `BadRequest ... Invalid value: 'custom'` (o3) | o3 rejects freeform apply_patch. Unset it in o3's catalog entry (2b). |
| `codex exec` works after edits, but the TUI retains the error | The daemon still holds old config/catalog. Restart it, then the TUI (2d–2e). |
| `invalid_encrypted_content` on every turn of a session that worked earlier; `continue` or resume fails the same way | The conversation holds encrypted reasoning items that another gateway deployment cannot decrypt. Configuration is fine. Start a fresh session with the same command and re-send its brief; state must already be in files. For team engineers, have the controller use `team.sh respawn <team dir> <engineer> -- <command>` with the Codex model rule applied again (controller skill: probe, else `--profile gpt61sol`); for other tmux agents, use `tmux respawn-window -k` with the original launch command, within the pane's ownership rules. |
| Shell works, but repeated `true`, `echo` or `sleep` prevents completion | The newer-model `model_messages.instructions_template` requests commentary updates every 30s. gpt-5-codex imitates them with no-op commands (`codex exec` diagnosis; [no-op loop](../../accident_story.md#codex-exec-noop-loop)). See "Optional: the `true` loop". |

## 1. Diagnose (read-only)

```bash
python3 -I ${AKAO_REPO_ROOT:-/root/akao-workflow}/skills/bring-codex-back/scripts/diagnose.py
```

The read-only script reports model/provider alignment, catalog `tool_mode` and
`supports_search_tool`, daemon start time versus config/catalog edits, running TUIs,
and recent session calls/errors. It flags code mode only on mismatched deployments,
and `tool_search` only on gpt-5-codex. Each `!!` line points to a fix below.

Probe available deployments with a 16-token request to each; the script never prints
the key:

```bash
bash ${AKAO_REPO_ROOT:-/root/akao-workflow}/skills/bring-codex-back/scripts/probe_gateway.sh            # likely names
bash ${AKAO_REPO_ROOT:-/root/akao-workflow}/skills/bring-codex-back/scripts/probe_gateway.sh gpt-7-sol  # or your own
bash ${AKAO_REPO_ROOT:-/root/akao-workflow}/skills/bring-codex-back/scripts/probe_gateway.sh --stable gpt-6.2-sol  # one backend?
```

`200` means usable; `400 ... not found`, absent; `426`, retiring with a date in the
message. Probe current availability rather than relying on historical results.
The models endpoint may also list non-Responses deployments. Availability must
come from the probe, not a historical list.

For manual inspection, read `~/.codex/sessions/YYYY/MM/DD/rollout-*-<thread>.jsonl`.
`turn_context` carries `model`, `sandbox_policy` and `approval_policy`.
Tool-call `payload.type` values are `function_call` / `custom_tool_call`; results use
`*_output`. Open `~/.codex/logs_2.sqlite` with Python's `sqlite3` and `?mode=ro`;
the `sqlite3` binary is not installed here.

## 2. Fix

Back up before editing. Codex/catalog updates can overwrite these local fixes.

```bash
cp -p ~/.codex/config.toml      ~/.codex/config.toml.bak-$(date +%Y%m%d)
cp -p ~/.codex/model_catalog.json ~/.codex/model_catalog.json.bak-$(date +%Y%m%d)
```

**a. Match model and deployment.** Define one provider per deployment. Select it with
top-level `model` / `model_provider`. Example in `~/.codex/config.toml`, using the
current GPT-6.1-Sol default:

```toml
model = "gpt-6.1-sol"
model_provider = "gpt61sol_gateway"

[model_providers.gpt61sol_gateway]
name = "AMD LLM Gateway - GPT-6.1-Sol"
base_url = "https://llm-api.amd.com/openai/gpt-6.1-sol"
wire_api = "responses"
query_params = { api-version = "2025-04-01-preview" }
env_http_headers = { "Ocp-Apim-Subscription-Key" = "AMD_LLM_API_KEY" }
```

For `codex -p gpt61sol`, put these top-level keys in `~/.codex/gpt61sol.config.toml`:

```toml
model = "gpt-6.1-sol"
model_provider = "gpt61sol_gateway"
```

**Profiles are files, not tables** (Codex 0.134+). `codex -p X` reads
`~/.codex/X.config.toml` and refuses to start while `config.toml` contains legacy
`[profiles.X]` or `profile = "X"`. Move each table into its own file and remove the
legacy entries. Any `wire_api = "chat"` prevents the whole config from loading;
use `"responses"`.

`utils/agent.sh` writes these providers and per-profile files. Its
`--codex-only` update refreshes Codex/catalog without rewriting configs or launchers.

Test a new pair before saving it, using `codex exec` with `-c` overrides (2c):
`-m gpt-6.1-sol -c model_provider=gpt61sol_gateway -c 'model_providers.gpt61sol_gateway={ name="...", base_url="...", wire_api="responses", query_params={ api-version="2025-04-01-preview" }, env_http_headers={ "Ocp-Apim-Subscription-Key"="AMD_LLM_API_KEY" } }'`.

Use TUI `/model` only when the provider already targets that deployment; it saves
the model name without changing the URL.

**b. Disable `tool_search` only for gpt-5-codex.** Leave gpt-6.x entries unchanged;
those deployments accept it. Separately, o3 rejects freeform tools
(`Invalid value: 'custom'`): set its `"apply_patch_tool_type": null`.
`"function"` is invalid in Codex 0.162.

```bash
python3 -I ${AKAO_REPO_ROOT:-/root/akao-workflow}/skills/bring-codex-back/scripts/patch_catalog.py gpt-5-codex
```

The script sets only `supports_search_tool: false` on the named entry and reports
the old and new values. It does not apply the separate o3 fix.

**c. Test without the daemon.** `codex exec` reads files in-process, isolating config
and catalog fixes from stale daemon state. Add `-m` / `-c` to test unsaved settings:

```bash
cd <trusted project dir>
timeout 300 codex exec --skip-git-repo-check \
  "Run 'ls' and 'head -3 <some file>', then report the exact output." </dev/null >/tmp/codex_test.log 2>&1 &
sleep 45; cat /tmp/codex_test.log
```

- Keep `</dev/null`; otherwise Codex waits at "Reading additional input from stdin...".
- Log to a file, not `| tail`, which hides output until Codex exits.
- Verify a successful shell tool call and the actual listing, not an empty success marker.

**d. Restart the daemon** to load the edits. All Codex TUIs on the box share it and
will disconnect. Check that none is mid-turn; ask the user before affecting a
session that is not yours:

```bash
codex app-server daemon restart      # JSON lines; ends with {"status":"restarted","pid":...}
ps -eo pid,lstart,args | grep '[a]pp-server --listen'   # new start time
```

**e. Restart each affected TUI.** Old-daemon connections keep failing until restart:
Ctrl+C twice, then `codex`. The `~/.local/bin/codex` wrapper checks `AMD_LLM_API_KEY`
and execs `/root/node_modules/.bin/codex`.

## 3. Verify in the TUI over tmux

For a worker window, use the controller's [window rules](../controller/SKILL.md#the-workers-agent),
including writing announcements and the two standing prompt exceptions. For the
user's own pane, stay within the requested recovery; those exceptions do not transfer.
Inspect the target pane/process first, send a shell/listing request literally,
submit separately with C-m, then capture its response. Use the brief's tmux-send
helper where available; verify real output and inspect recent tool calls with diagnose.py.

## Recovery safeguards

- **Separate text and submission.** Use literal text then C-m in another call;
  verify delivery with a capture. A combined send can paste the Enter itself.
- **Test setup without changing `~/.codex`.** Run its config step with
  `HOME=<scratch>` and then `HOME=<scratch> CODEX_HOME=<scratch>/.codex codex exec ...`
  (`exec` bypasses the daemon). Test profiles sequentially; parallel runs on a fresh
  scratch home produce harmless sqlx/skills-install ERRORs.
- **Avoid self-matching process patterns.** `pkill -f '<pattern>'` can match and kill
  its invoking shell (exit 143/144). Use `pgrep -f 'exe[c]'`-style patterns or explicit PIDs.
- **Distinguish binaries.** `/root/.local/bin/codex` wraps
  `/root/node_modules/.bin/codex`. The daemon has a separate, possibly newer copy in
  `~/.codex/packages/app-server-daemon/releases/<ver>/`.
- **Interrupt loops with Esc** (`tmux send-keys -t <pane> Escape`).
- **Edit config selectively.** Codex updates `~/.codex/config.toml` itself, including
  `[tui.model_availability_nux]` counters. Do not overwrite it with an old full copy.

## Optional: the `true` loop

If shell output works but no-op calls continue, the following optional change edits
the gateway model's system prompt. Agree it with the user first. Back up
`model_catalog.json`, edit that model's `instructions_template`, then restart the
daemon (2d) and affected TUIs (2e):

- In `# Working with the user`, replace the two-channel list (`commentary` / `final`) with:
  "You do your work by calling the provided tools directly. When done, reply with a
  plain-text final answer. There are no separate message channels."
- In `## Intermediary updates`, drop "You provide user updates frequently, every 30s" and the
  `commentary` lines; add "Never run no-op or placeholder commands (`true`, `echo`, `sleep`)
  to send an update or pass time. Once you have the information, stop and answer."

Limit this change to the affected model entry.

## Rollback

```bash
cp ~/.codex/config.toml.bak-<date> ~/.codex/config.toml
cp ~/.codex/model_catalog.json.bak-<date> ~/.codex/model_catalog.json
codex app-server daemon restart     # then restart the TUIs
```
