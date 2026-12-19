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
Shell failures can come from three separate choices (ww42, 2026-10-10):

1. **Offered tools**: Codex looks up `model` from `~/.codex/config.toml` in
   `~/.codex/model_catalog.json` (`model_catalog_json = ...`).
2. **Served model**: the provider's `base_url` selects the deployment.
   `https://llm-api.amd.com/openai/<deployment>` serves `<deployment>` regardless of
   the `model` setting.
3. **Loaded configuration**: the TUI uses a background **app-server daemon**, which
   reads config and catalog only at startup.

**Match `model` to the final path segment of its provider's `base_url`.**
This aligns the stock catalog's tools with the served model. Also check provider
syntax, deployment-specific tool support, and whether the daemon loaded your edits.

Follow the repo's [role](../../CLAUDE.md#the-roles) and
[credential](../../CLAUDE.md#credentials) rules. Troubleshooting does not change your
assigned role or grant control of a user-owned tmux window.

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
| `invalid_encrypted_content` on every turn of a session that worked earlier; `continue` or resume fails the same way | The conversation holds encrypted reasoning items that another gateway deployment cannot decrypt. Configuration is fine. Start a fresh session with the same command (for a tmux agent, `tmux respawn-window -k` with the original launch command) and re-send its brief; state must already be in files. |
| Shell works, but repeated `true`, `echo` or `sleep` prevents completion | The newer-model `model_messages.instructions_template` requests commentary updates every 30s. gpt-5-codex imitates them with no-op commands. Observed in `codex exec`, not the TUI; see "Optional: the `true` loop". |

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
```

`200` means usable; `400 ... not found`, absent; `426`, retiring with a date in the
message. Probe current availability rather than relying on historical results.
On 2026-10-10, gpt-6.1-sol, gpt-6-sol, gpt-6-luna, gpt-6-astra, gpt-5.6-sol, gpt-5.5,
gpt-5.x-codex and gpt-5 served; o3 and gpt-5.2 were retiring (o3: 2026-10-15).
`https://llm-api.amd.com/openai/models` also lists models, including non-Responses ones.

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
GPT-6.1-Sol default established on 2026-10-10:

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

The setup scripts write this configuration: `$AKAO_REPO_ROOT/utils/agent.sh` and
`setup-codex-cli.sh` in [akao-amd/codex](https://github.com/akao-amd/codex)
(checkout `/2026/nocopy/codex`). Both were updated 2026-10-10 and tested with `-p`
profiles default, `gpt5` and `o3`.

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
- Verify `exec /bin/bash -lc ls ... succeeded` and the actual listing.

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

For a **worker window**, follow the controller skill's
[window-ownership rules](../controller/SKILL.md#the-workers-agent), including its
writing announcements and two standing prompt exceptions. For the **user's own
Codex pane**, act within their requested recovery scope; the worker prompt
exceptions do not transfer to it.
The pane below is an example; use the intended session's pane.

```bash
tmux list-panes -a -F '#{session_name}:#{window_index}.#{pane_index} #{pane_pid} #{pane_current_command}'
pgrep -P <pane_pid> -a                          # is codex running in that pane?
tmux send-keys -t :3.0 -l "Run ls and cat rustfmt.toml, then show me the exact output."
sleep 1; tmux send-keys -t :3.0 C-m             # submit separately, as in the controller procedure
sleep 40; tmux capture-pane -p -t :3.0 -S -100 | grep -v '^\s*$' | tail -40
```

Then inspect the session's recent tool calls with `diagnose.py`.
Expect `exec_command {"cmd":"ls"}` and no `true` loop.

## Pitfalls met while doing this

- **Separate text and submission.** A fast combined `send-keys` becomes a paste with
  Enter inside it. Send text with `-l`, then `C-m` in a separate call; plain `Enter`
  did not submit in the Codex sessions documented by the controller procedure.
- **Test setup without changing `~/.codex`.** Run its config step with
  `HOME=<scratch>` and then `HOME=<scratch> CODEX_HOME=<scratch>/.codex codex exec ...`
  (`exec` bypasses the daemon). Test profiles sequentially; parallel runs on a fresh
  scratch home produce harmless sqlx/skills-install ERRORs.
- **Avoid self-matching process patterns.** `pkill -f '<pattern>'` can match and kill
  its invoking shell (exit 143/144). Use `pgrep -f 'exe[c]'`-style patterns or explicit PIDs.
- **Distinguish binaries.** `/root/.local/bin/codex` wraps
  `/root/node_modules/.bin/codex`. The daemon has a separate, possibly newer copy in
  `~/.codex/packages/app-server-daemon/releases/<ver>/`.
- **Reload hand edits.** After catalog or provider changes, restart the daemon (2d),
  then affected TUIs (2e).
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
