# Design rationale

Akao manages workers; oaka compiles plans into standalone scripts. Tools own
repeatable execution; agents own task-specific judgment. Read this rationale on
demand. Commands: [README](README.md), [oaka](oaka/README.md); contracts:
[DEVELOPMENT](DEVELOPMENT.md), validation in [TEST](TEST.md), rules in
[CLAUDE](CLAUDE.md) and the role skills, incidents in [accident_story](accident_story.md).

## Worker deployment

- Named containers and consistent mounts make tasks portable. Configuration owns
  host differences; entrypoint overrides and orphan reaping keep container lifetime
  independent of the serving engine.
- Explicit images prevent stale defaults. Validation before mutation prevents
  incompatible adoption. Idempotence recovers partial setup; refresh still changes tools.
- The console's tmux keeps interactive agents visible together. Headless requests
  remain separate. Vendor-specific creation flags preserve a shared worker interface.
- Shared InferenceX keeps clients consistent; preserving local work and an explicit
  keep-existing option protect measurements.

The contracts are in [init](README.md#akao-init-nick-name---image-tag) and
[worker lifecycle](README.md#briefing-and-retiring-workers-akao-task-akao-open-akao-rm).

## Artifacts and transport

- A pinned artifact root survives week changes. Controller and worker roots have
  separate ownership; named controllers avoid record collisions. Purpose-specific
  checkouts avoid moving serving trees. Sorting evidence, source, binaries and caches
  keeps journal records practical to retain.
- Each host's year tree contributes to one superset. Copies therefore merge at the
  source path without deleting destination content. Tar avoids a new rsync dependency.
  Root-owned artifacts require noninteractive escalation; a narrowly mounted Docker
  helper supports logins without sudo, with explicit permission failures as fallback.
- Docker invokes SSH from PATH, so a wrapper carries the same configuration as akao.
  Command transport disables login-only RemoteCommand behavior; host paths come
  from configuration because a login's HOME need not identify the artifact home.

Contracts: [artifact layout](CLAUDE.md#where-you-are),
[transport](README.md#akao-cp-src-dst), [invariants](DEVELOPMENT.md#akao-design-invariants).

## Measurements

- Generated scripts make human reruns equivalent to tool execution. Drafting permits
  judgment; checks and compilation avoid rebuilding a driver for each task.
- Fixed client policy and explicit OFFSPEC variations preserve comparability.
  Reporting the first scored burst after in-client warmup preserves full prefill;
  later repeats can benefit from caching or compilation. Cold per-server caches
  provide a baseline; warm-cache reuse is explicit.
- Lockstep measures servers under each other's load. Its slowest-server measurement
  describes throughput sustained by every member. Trace clients share capture policy
  and live probes. Profiled passes distort throughput; skipping warmup is an OFFSPEC
  exception with no performance number.
- Gate-based bisects distinguish regressions from infrastructure failures, and
  retain measurements as well as verdicts. A-B-A preserves the return control even
  when B fails, exposing state carried across swaps.
- Process identity and pidfds protect other users from PID/group reuse and catch
  survivors before another install. Leader-only TERM avoids scheduler termination;
  bounded KILL and cleanup grace make exit verifiable. Unverified cleanup fails
  and retains diagnostic caches.
- Doctors work without Rust; sgl-eval avoids replacing image SGLang.

Contracts: [workflow](oaka/README.md#workflow), [clients](oaka/README.md#fixed-sequence-throughput),
[ownership](DEVELOPMENT.md#server-ownership-and-caches), [tests](TEST.md).

## Source stacks

- One venv makes stacks plan-wide; lazy imports and JIT make live replacement unsafe.
- Recipes own installation; plans select trees/revisions/cache policy. Separate cache
  cleaning from rebuilding install state; restore recipe edits while preserving patches.
- Architecture-specific recipes follow the image's builds and dependency order.
  Deviations belong in the recipe. PYTHONPATH must select the requested tree; import
  paths and git HEAD establish what ran because version strings can mislead.
- Local revisions avoid network surprises. Endpoint checks and post-bisect recovery
  align source, editable Python and built kernels.

Contracts: [stacks](oaka/README.md#stack-stackpackage-stackstoml),
[invariants](DEVELOPMENT.md#traces-stacks-and-test-isolation).

## Recipes and mirrors

- One library and in-file variants prevent drift. Overlays keep compact deltas;
  library-only references avoid archive dependencies. Legacy names preserve old plans.
- Architecture/ROCm targets prevent a recipe from silently running in an incompatible
  environment. Plans own resources; oaka owns their engine flags and device variables.
  Listener-based ports are pinned per plan; briefs allocate them across workers.
  A host-wide registry introduces claim/lock races and ambiguous stale claims.
- Suites fix what is measured, while profiles fix what is served. The user's
  "MI45x DPX standard full sweep" is a named matrix; layouts remain ordinary plans
  because resources differ by layout. PD is a reusable recipe whose processes share
  normal ownership checks; router readiness must prove generation through its servers.
- A mirror supplies evidence and a brief; translating a recipe remains judgment.
  Label unsupported behavior beside results. Dashboard reproduction needs actual
  image, commit and logs: curves combine runs and configured arguments can differ.

Contracts: [recipes](oaka/README.md#profiles-profilesmodelrecipetoml),
[suites](oaka/README.md#suites-suitesnametoml), [mirrors](README.md#akao-mirror-nick-name---conf-terms).

## Repository delivery

Skills, tools and library share a checkout so review and delivery stay aligned.
A clone per worker permits independent fixes. Bundles deliver unpushed history
offline and preserve worker work. Patches keep reviewed fixes with task evidence;
requested pushes remain an alternative. Static binaries avoid image glibc coupling.
Private console state stays ignored and is never shipped.

Contracts: [delivery](README.md#dev-environment-the-console),
[tool fixes](CLAUDE.md#fixing-the-tools), and [private state](DEVELOPMENT.md#runtime-state).

## Roles and knowledge

Controller, worker and engineer identify responsibility, rather than physical
location or agent brand; the established controller name preserves continuity.
Defaults and explicit task scope determine grants. Separate team sessions protect
the user's conversations. Transport preserves grants and exact targets/sessions.
Callback callers yield to their servicing conversation to avoid deadlock. Runtime
credentials avoid recorded literals and false assumptions of shared private paths.

The user's helper decision stays verbatim:
> "an agent on my laptop
> offering service through a port here is not a engineer, but a helper"

A curated ledger carries scoped claims, evidence and supersession; the archive stays
cold evidence. Controller-built reading lists and daily digests provide context
without new approval gates. Git Markdown works offline and makes edits reviewable;
one git route avoids competing deliveries. A database or mount-level isolation is
conditional on measured need or read logs. Similarity does not establish authority.
Self-contained HTML keeps figures offline and reviewable within journal constraints.
The user's HTML decision stays verbatim:
> "augment akao-workflow so that html can be
> checked in"

Contracts: [roles](CLAUDE.md#the-roles), [remote work](CLAUDE.md#local-and-remote-agents),
[knowledge](CLAUDE.md#knowledge-the-ledger-and-reading-lists),
[ledger practice](skills/controller/SKILL.md#the-ledger).

## Open designs

Legacy profiles: [Backlog](DEVELOPMENT.md#backlog).
