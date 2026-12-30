# Design rationale

Rationale: tools own execution; agents own judgment. Commands:
[akao](README.md), [oaka](oaka/README.md); contracts: [DEVELOPMENT](DEVELOPMENT.md);
validation: [TEST](TEST.md); rules: [CLAUDE](CLAUDE.md) and skills; incidents:
[accident_story](accident_story.md).

## Worker deployment

- Names and mounts make tasks portable. Configuration owns host differences;
  entrypoint overrides and orphan reaping separate container and engine lifetimes.
- Explicit images prevent stale defaults. Validation before mutation prevents
  incompatible adoption. Idempotence recovers partial setup; refresh still changes
  tools.
- Console tmux keeps agents visible; headless conversations stay separate.
  Vendor-specific creation flags preserve one worker interface.
- Shared InferenceX keeps clients consistent; preserving local work and an explicit
  keep-existing option protect measurements.

Contracts: [init](README.md#akao-init-nick-name---image-tag).

## Artifacts and transport

- A pinned artifact root survives week changes. Controller and worker roots have
  separate ownership; named controllers avoid record collisions. Purpose-specific
  checkouts avoid moving serving trees. Sorting evidence, source, binaries and caches
  keeps journal records practical to retain.
- Each host's year tree contributes to one superset. Copies therefore merge at the
  source path without deleting destination content. Tar avoids a new rsync dependency.
  Root-owned artifacts require noninteractive escalation; a narrowly mounted Docker
  helper supports logins without sudo: Docker-group access is already root-equivalent.
  Otherwise permission failures are explicit.
- Docker invokes SSH from PATH, so a wrapper carries the same configuration as akao.
  Command transport disables login-only RemoteCommand behavior; host paths come from
  configuration because a login's HOME need not identify the artifact home.

Contracts: [layout](CLAUDE.md#where-you-are), [transport](README.md#akao-cp-src-dst).

## Measurements

- Scripts make human reruns equivalent to tool execution. Drafting permits judgment;
  checks/compilation avoid rebuilding drivers.
- Fixed client policy and explicit OFFSPEC variations preserve comparability.
  Reporting the first scored burst after in-client warmup (the user's norm, 10-23)
  preserves full prefill; later
  repeats can benefit from caching or compilation. Cold per-server caches provide a
  baseline; warm-cache reuse is explicit.
- Lockstep measures servers under each other's load. Its slowest-server measurement
  describes throughput sustained by every member. Trace clients share capture policy and
  live probes. Profiled passes distort throughput; skipping warmup is an OFFSPEC
  exception with no performance number.
- Gate-based bisects distinguish regressions from infrastructure failures, and
  retain measurements as well as verdicts. A-B-A preserves the return control even when
  B fails, exposing state carried across swaps.
- Process identity and pidfds protect other users from PID/group reuse and catch
  survivors before another install. Leader-only TERM avoids scheduler termination;
  bounded KILL verifies exit. Post-KILL grace avoids rejecting good runs while GPU
  processes remain in D state. Unverified cleanup fails and retains diagnostic caches.
- Doctors work without Rust; sgl-eval avoids replacing image SGLang.

Contracts: [clients](oaka/README.md#fixed-sequence-throughput).

## Source stacks

- One venv makes stacks plan-wide; lazy imports and JIT make live replacement unsafe.
- Recipes own installation; plans select trees/revisions/cache policy. Separate cache
  cleaning from rebuilding install state; restore recipe edits while preserving patches.
- Recipes follow image builds/dependency order and record deviations. PYTHONPATH,
  imports and git HEAD establish what ran; version strings can mislead.
- Local revisions avoid network surprises. Install the bad endpoint first to prove
  the recipe works; reinstall after git bisect reset to align source, Python and
  kernels.

Contracts: [stacks](oaka/README.md#stack-stackpackage-stackstoml).

## Recipes and mirrors

- One library and one file per recipe, including variants (user, 12-01), prevent drift.
  Overlays keep compact deltas; library-only references avoid archive dependencies.
  Legacy names preserve old plans.
- Architecture/ROCm targets prevent incompatible recipes. ROCm comes from
  .info/version because HIP reports its own version. Plans own resources; oaka owns
  their engine flags and device variables. Listener-based ports are pinned per plan;
  briefs allocate them across workers. A host-wide registry races with compile writing
  the lock last; stale claims are ambiguous, and retained locks would exhaust the 200
  ports.
- Suites fix what is measured, while profiles fix what is served. The user's
  "MI45x DPX standard full sweep" is a named matrix; layouts remain ordinary plans
  because resources differ by layout. PD is a reusable recipe whose processes share
  normal ownership checks; router readiness must prove generation through its servers.
- A mirror supplies evidence and a brief; translating a recipe remains judgment.
  Mirrored images may have no SGLang, so engine-neutral clients matter. Label
  unsupported behavior. Dashboard reproduction needs actual image, commit and logs:
  curves combine runs and configured arguments can differ.

Contracts: [recipes](oaka/README.md#profiles-profilesmodelrecipetoml),
[mirrors](README.md#akao-mirror-nick-name---conf-terms).

## Repository delivery

Skills, tools and library share a checkout so review and delivery stay aligned. A clone
per worker permits independent fixes. Bundles deliver unpushed history offline and
preserve worker work. Patches keep reviewed fixes with task evidence. Requested pushes
remain an alternative (user, 2026-10-16). Static binaries avoid image glibc coupling.
Private state stays ignored and unshipped; default .state avoids a variable to forget in
tmux or a non-login shell. `/<year>/nocopy` is year-scoped workspace, not configuration.

Contracts: [delivery](README.md#dev-environment-the-console),
[state](DEVELOPMENT.md#runtime-state).

## Roles and knowledge

Controller, worker and engineer (user, 2026-12-09) identify responsibility rather than
location; the established controller name preserves continuity. One engineer role
fits development and review because the same agent often does both. Role defaults
and explicit scope determine grants. Separate team sessions avoid synchronized input, protect user
conversations and retire as one session. Shared hosts/windows do not imply task ownership.
Transport preserves grants and exact targets/sessions. Callback callers yield to their
servicing conversation to avoid deadlock. Runtime credentials avoid recorded literals
and false assumptions of shared private paths.

[Teams](skills/controller/teams.md) scope peer review and communication to one unit.
Local message numbers and engineer names can repeat across teams. A single controller
owns dependencies and integration so engineers need no access to sibling records.
A [granter](skills/granter/SKILL.md) can keep an engineer moving when its harness asks
again about an authorized operation. Separate delegation records keep the requester
from defining its own permission scope. The model name grants no authority.

Helper decision (user, 2026-12-10), verbatim:
> "an agent on my laptop
> offering service through a port here is not a engineer, but a helper"

A curated ledger (user, 2026-12-07..09) carries scoped claims, evidence and
supersession; the archive stays cold evidence. The user wants controller-built reading
lists and daily digests without new approval gates. Git Markdown works offline and makes
edits reviewable; one git route avoids competing deliveries. A database is only a future
option for structured benchmark results on measured need; mount-level isolation depends
on read logs. Similarity does not establish authority. Self-contained HTML keeps figures
offline and reviewable within journal constraints; the journal's `.gitignore` tracks
`*.html` from script-journal's same-day commit. HTML decision (user, 12-10),
verbatim:
> "augment akao-workflow so that html can be
> checked in"

Persistent agent memory is per-agent and unreviewed, so it drifts from the records and
ledger; it holds only what the user names. Reports must not overstate progress or hide
failures. Decisions (user, 2026-12-29), verbatim:
> "Memory is by default never updated, for any agents.  Only those I mentioned
> explicitly should go there."

> "Be humble for progresses and be honest for failures.  Never hide failures."

[Contract](CLAUDE.md#memory-and-honesty-every-role).

Contracts: [knowledge](CLAUDE.md#knowledge-the-ledger-and-reading-lists),
[ledger](skills/controller/SKILL.md#the-ledger).

## Open designs

Legacy profiles: [Backlog](DEVELOPMENT.md#backlog).
