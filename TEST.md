# Testing

Use three validation layers, in increasing cost:
- **Layer 1 is required for every change**, including documentation changes.
- Add layer 2 for changes to `oaka/templates/` or script execution.
- Add layer 3 for changes to machine prerequisites (paths, environment variables,
  tools), and after machine setup.

Run the commands below from the repository root unless stated otherwise.
[DEVELOPMENT.md](DEVELOPMENT.md#build--test) covers build setup and implementation
invariants. Runtime estimates are approximate; recorded GPU throughput and
installation times are historical references, not current validation results.

## 1. Hermetic: `cargo test` (~30 s, no GPU, no network)

```bash
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

For the standalone Python 3.10+ callback client, also run:

```bash
python3 -B -m unittest discover -s tests -v
```

The Python suite also checks tracked Markdown links/anchors, the AGENTS symlink
and role preload budgets (`test_docs.py`), plus controller team and tmux-send
scripts against a tmux stand-in (`test_team.py`, `test_tsend.py`). Team tests cover
local peer routing, repeated names and independent inbox IDs and acknowledgements.
The granter is an agent procedure. These tests do not exercise live prompt decisions.
`test_launch_agent.py` runs `utils/launch_agent.sh` against stand-in launchers, akao and
gateway answers; after changing its flags, also start each harness it affects once.

`test_worker_push.py` exercises token-free fork pushes, internal masking,
lease/creation races and failure cleanup using scratch Git repos and gh/remote stand-ins.
`test_worker_commit.py` uses a rewriting hook to verify exhaustion failure,
settling amendments and immediate lint-failure handling.

### Standalone callback client

Keep `tests/test_local_agent.py` hermetic: loopback stand-ins, no live bridge or
credentials. Cover JSON/multipart requests, repeated files and pull hints,
origin metadata, `SRA_TOKEN`/`SRA_TOKEN_FILE`, CLI/MCP no-wait submission and job
lookup, terminal `ok`/`fail`, and pending/timeouts never treated as success.
The distributed `utils/local_agent.py` must work without the sibling bridge or
third-party packages. Its canonical source is
`nocopy/cursor_with_remote_agent/scripts/local_agent.py`; keep both copies
identical when updating it. Behavioral expectations follow the
[shared callback contract](CLAUDE.md#local-and-remote-agents).

### Rust unit tests

Module tests cover profile overlays, `extends`, variants (composition, conflicts
and legacy names), plan validation messages, compile output (`bash -n` on every
script), draft generation, and akao's TSV, config and argument-vector builders.

### Generated-script integration tests

`oaka/tests/run_all.rs` executes the real oaka binary and generated Bash against
stand-ins for SGLang (PYTHONPATH), InferenceX (`OAKA_INFX`) and sgl-eval (PATH).
`OAKA_GPUS` supplies synthetic GPU architecture data. Extend the short Python
stand-ins at the top of that test file for runtime changes.

Coverage includes:
- Two-server plans, startup crashes, failed GSM8K gates and double Ctrl-C during
  startup, with no surviving processes.
- vllm (`bin/vllm`) and ATOM (`atom.entrypoints.openai_server` on PYTHONPATH):
  flags, readiness, startup crashes and doctor engine checks. Their
  `GET /health` returns 503 until `FAKE_READY_DELAY`, then 200.
- Artifact-root doctor output and `check` warnings, setting `AKAO_ARTIFACT_ROOT`
  only for relevant cases and removing it from the sandbox otherwise.
- PD server flags and GPU assignments, router startup after servers, and a
  prefill crash before router startup. The `sglang_router.launch_router`
  stand-in returns 503 from `POST /generate` until `FAKE_ROUTER_DELAY` elapses
  and its servers are listening.
- Two-server lockstep with one server slowed by port: synchronize every repeat
  of every point, stop the other client after a failure, write the slowest
  server's `summary.csv`, and stop clients with servers on Ctrl-C.
- Trace clients using a simulated SGLang scheduler and profiler V2:
  arm only during 50–85% of the measured burst, emit one trace per TP rank,
  return exit 3 for a point incomplete after all passes, and stop at the
  probe if profiler behavior violates capture policy.
- Stack operations using `fakepkg` in a temporary git repo. Each commit sets
  `SPEED`, which fake InferenceX reports as tok/s; `BROKEN` forces recipe
  failure. Test install, verification, cleaning, dirty-tree rejection,
  recipe failure, running-server rejection, A-B-A `compare.csv`, and a bisect
  that skips a broken commit and identifies the planted regression.
  These tests fail by design if a real SGLang server runs in the same container:
  `stack.sh` refuses to replace its stack.
- ROCm compatibility: `oaka check` rejects an incompatible profile, and scripts
  compiled for 10.1 refuse server startup with `OAKA_ROCM=10.0.0`. Pin
  `OAKA_ROCM` and remove `GPU_ARCH_LIST` in the sandbox to isolate host settings.

### Server ownership and teardown

`oaka/tests/server_teardown.rs` tests the generated stdlib helper with real
CPU-only process groups and pidfds: leader-only TERM, the full 60-second grace
using a synthetic clock, survivors named after the 120-second ceiling, a dead
leader with a live child, a wrong-start-time decoy, identity revalidation,
unknown state, unavailable pidfds, a parent dying before bootstrap, missing
startup acknowledgement, cancellation before server exec, and default
SIGPIPE/SIGXFSZ in the executed server.

Generated-step tests also verify that unknown ownership retains caches and
fails an otherwise successful run while preserving an existing gate-failure
exit code. An unregistered bootstrap (unavailable pidfds or late identity)
must be reaped and reported as never started, without executing server code
or leaving processes. Failure to reap must fail cleanup.

### akao integration tests

These tests never contact a real remote host. SSH runs stand-in remote scripts
locally through `AKAO_SSH`; Docker and tmux stand-ins are placed on PATH.

- `akao/src/init.rs`'s
  `the_repo_reaches_a_worker_without_touching_its_work` uses real git repos:
  initial clone, fast-forward, preservation of a worker's own commit followed
  by an explicit rebase, and no changes to uncommitted work or other branches.
- `akao/tests/mirror.rs` runs `akao mirror --dry-run` with a temporary
  InferenceX repo, stand-in SSH (`FAKE_GFX` supplies host KFD architecture) and Docker (`FAKE_EXISTING`
  supplies an existing container). Dry-run cases check initialization commands
  and architecture/image rejection before host mutation. `--dashboard` cases
  remove the clone and use a PATH `curl` stand-in for canned API JSON and a
  commit tarball with the mid-2026 `.github/configs` layout. Check brief points,
  server arguments, run image, and rejection of unknown runs, missing commits
  or ambiguous curves. `mirror.rs` unit tests cover root-level configs,
  `inferencex-e2e/` configs with `configs/deprecated/`, launcher script lookup
  and brief generation. Init cases cover `--image`, existing-container image
  adoption, and NVIDIA `--gpus all`.
- `init_refresh.rs`: adopt an existing image and pinned or legacy root when
  `--image` is omitted; reject missing images, conflicts or replaced containers
  before mutation. Never interpret unreadable Docker state as an absent worker.
  `--keep-infx` selects verification, not synchronization. Real-git tests in
  `init.rs` reject missing/non-git checkouts and preserve HEAD, origin/main,
  branches and local edits.
- `init_daemon.rs`: preserve Docker connection errors, add a start hint only
  for a definitely stopped daemon, and never start it.
- `ssh.rs`: `Runner` timeouts, conditional `-F`, no BatchMode, complete
  `AKAO_SSH` override, and defaults taking precedence over per-host config.
- `cp.rs` (two temporary hosts) and `cp_local.rs` (real tar with remapped
  `/<year>`): source-path preservation for `nick:`/`:`, merge without deletion,
  literal explicit destinations, escalation for root-only artifacts and rejection cases.
- `task.rs`: artifact root, next number, exact brief content, invalid inputs,
  exhausted numbering, concurrent tasks receiving distinct directories,
  and no changes on dry runs or failure.
- `open.rs`: command quoting, tmux session selection, `--continue`/`--resume`,
  and rejection of duplicate windows or missing sessions, workers or directories.
- `rm.rs`: running, stopped, paused and dead containers; ID-based removal;
  `--rm` races; `--home` only after a successful mount census; data preserved
  on dry runs and failures.
- `doctor.rs`: stand-in coverage for [environment checks](#3-environment-akao-doctor-oaka-doctor-seconds-read-only).
- `hbm_stream.rs`: host-only HBM utility Python reports without RVS or ROCm.
  Cover selected DPX partitions, physical sensor ownership, loaded power/clock
  samples, missing telemetry, failed/incomplete runs, GPU index mapping, and
  refusal before benchmarking if the output directory or GPU probe fails.

## 2. Real GPU smoke (~2 min)

Requires a ROCm GPU, SGLang, `/<year>/nocopy/InferenceX` (cloned by akao init)
and gpt-oss-20b weights. **Never download weights without asking the user.**
The documented weight paths are `/model/gpt-oss-20b-bf16` in workers and
`/2026/nocopy/gpt-oss-20b-bf16` on the controller console.

```bash
cargo build -p oaka && O=$PWD/target/debug/oaka && S=$(mktemp -d /tmp/oaka-smoke-XXXX) && cd $S
$O draft --profile gpt-oss-20b --gpus 0 --client fixed-seq
sed -i 's/^isl_osl = .*/isl_osl = [[1024, 128]]/; s/^conc = .*/conc = [4]/' plan.toml
# console only:  sed -i 's|^# model = .*|model = "/2026/nocopy/gpt-oss-20b-bf16"|' plan.toml
$O run; echo "exit $?"
pgrep -af sglang.launch_server || echo "no leftovers"
cd / && rm -rf $S
```

Pass criteria: exit 0, one result row and "no leftovers". Select an idle GPU with `amd-smi metric --usage` rather than assuming GPU 0 is free.

### Stack smoke

Run this for changes to `oaka/templates/stack.sh.j2`,
`oaka/templates/install.sh.j2` or the library's `stacks.toml`.
It replaces packages in the container's venv, so use a disposable
container from a local `rocm/sgl-dev` image, never one anyone is using.
Mount `/<year>` read-only; use `docker cp` to install the static oaka and a
library copy selected by `OAKA_LIB`. Run oaka from `bash -i` so
`/etc/bash.bashrc` exposes the image's AITER on PYTHONPATH, as in a real worker.

Use the smoke plan above with `oaka draft ... --stack sglang`,
`tree = "/m2/sglang-tree"` and `commit = "<the image's HEAD>"`.
Then replace `commit` with `commits = ["<HEAD>", "<HEAD~1>", "<HEAD>"]`.
Check `sglang ok: ... imports from the tree`, A-B-A A2/A1 near 1.0, and a clean
`git -C <tree> status --untracked-files=no`. Remove the disposable container
with `docker rm -f` afterward.

The shipped Triton source recipe remains gfx1250-only. Historical smoke results
are in [stack smoke](accident_story.md#ww42-stack-smoke); they do not validate today's build.

## 3. Environment: `akao doctor`, `oaka doctor` (seconds, read-only)

Doctor checks run on the machine where each tool is used. They use deployed
binaries, do not require a Rust toolchain, and do not replace layer 1.
Each reports `ok`/`warn`/`FAIL` with a remedy and exits 1 if any check fails.

### Controller console: `akao doctor`

Checks include:
- Config root (`AKAO_CONFIG_ROOT`, otherwise `$AKAO_REPO_ROOT/.state`),
  `hosts.tsv`, home template, deployment sources including runnable
  `oaka/bin/oaka`, and Docker CLI.
- SSH configuration and keys: `.ssh/config`, a private key beside it, and
  every referenced `IdentityFile`.
- The first `ssh` on PATH uses `<config root>/.ssh/config`, verified against
  `ssh -F <config> -G` for every host so Docker contexts use matching settings.
  A `RemoteCommand` entry fails unless that SSH wrapper disables it for command
  calls. Warn if the console or home-template wrapper differs from `utils/ssh`.
- Checkout shipped by init (`AKAO_REPO_ROOT`): fail if missing, warn if dirty.
- Controller facilities, warning-only: artifact root, `tmux`, `claude`,
  `curl` for `akao mirror --dashboard`, and the InferenceX clone for revision-based mirrors.

### Worker container: `oaka doctor`

Init runs this as its final step. Checks include:
- Library profiles and `stacks.toml` resolve.
- `pidfd`: Python and kernel pidfd support required by server ownership;
  fail if unavailable.
- Visible GPUs (AMD KFD topology or NVIDIA `nvidia-smi`), plan-GPU/HIP to
  amd-smi index mapping where needed, and ROCm version (not required on NVIDIA).
- InferenceX checkout and imports, plus `trace` compatibility with the
  interfaces wrapped by trace clients.
- Available Python serving engines (SGLang, vllm, ATOM); fail only if none is found.
- `pd router` (the `sgl-router` binary, otherwise Python `sglang_router`) and
  `pd mooncake`; warn when a compatible PD profile needs a missing component.
- Artifact root; worker repository clone (`AKAO_REPO_ROOT`, warning-only);
  `sgl-eval` and `oaka` on PATH (warning-only).
- `cargo` on PATH or in `~/.cargo/bin` when a `stacks.toml` recipe uses it
  (warning-only).
- `ps` process inspection for akao init's advisory refresh refusal (warning-only;
  install procps if unavailable).

Run doctors after init and first when diagnosing environmental failures.
`cargo test` checks doctor behavior through `akao/tests/doctor.rs` and
`oaka/tests/run_all.rs`. Every new prerequisite (environment variable, path or
tool) needs a doctor check.

### Agent launchers: `utils/agent.sh`

No automated test covers `agent.sh`; it needs npm, PyPI and the gateway. After
changing grok's part, check both a fresh and an existing install:

```bash
H=$(mktemp -d)                    # fresh venv, config and launcher; console's Claude
HOME=$H AGENT_INSTALL_DIR=/root bash utils/agent.sh --grok-only
bash utils/agent.sh --grok-only   # existing install: keeps the venv, rewrites the rest
grok --stop-proxy                 # the next launch starts the proxy with the new config
grok -p 'Reply with just OK.'
grok -p "Use the Bash tool to run 'echo grok-tool-ok' and reply with its output." --allowedTools Bash
GROK_MODEL=grok-4.3 grok -p 'Reply with just OK.'
```

Expect the answers, one `litellm` process after two simultaneous first launches,
and neither key in `~/.local/share/grok-proxy/proxy.log`.

After changing gemini-neon's part, or the launcher template both share, run the same with
`--gemini-only`, `gemini-neon`, `GEMINI_NEON_MODEL=gemini-3.8-flash` and
`~/.local/share/gemini-neon-proxy/proxy.log`, plus a multi-step tool chain (Write, Read,
Edit, then Bash), where Gemini's thought signatures must survive the proxy. A template
change must leave `~/.local/bin/grok` byte-identical unless grok's part changed.

After changing the Codex update path, `bash utils/agent.sh --codex-only` on an existing
install must report the old and new versions and rewrite only `~/.codex/model_catalog.json`
(and the npm project's unchanged `.npmrc`)
(compare `ls -l --time-style=full-iso ~/.codex ~/.local/bin` before and after), and
`bash -c 'source utils/agent.sh; declare -F update_codex'` must install nothing.

Then the sandbox, interactively in a scratch folder (`grok`, no flags): it starts in auto
mode; `python3 -c 'print(2+2)'` runs without a prompt; `echo x > /root/grok_probe.txt`
fails read-only; `curl https://example.com` is refused by the sandbox (403). A
"can't check actions" dialog on a plain command means the sandbox is off: check
`bwrap` and `socat` and the debug log's `sandbox disabled` line.
