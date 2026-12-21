---
name: upstream-pr
description: Rules for pull requests to upstream projects such as ROCm/aiter and sgl-project/sglang — checking existing PRs and kernels first, test admission, platform-free public text, draft status, project-perspective review and sampled validation. Use before preparing, reviewing, filing or replying on an upstream PR, in any role.
license: "Copyright © Advanced Micro Devices, Inc., or its affiliates. All rights reserved."
metadata:
  author: akao
  version: "1.0.0"
  category: development
  tags: ["upstream", "pull-request", "review", "aiter", "sglang"]
compatibility:
  universal: true
---

# Upstream PRs (every role)

Moved from CLAUDE.md, which keeps the platform-free rule and the trigger to read
this skill. These rules bind every role.

For PRs to upstream projects such as ROCm/aiter and sgl-project/sglang. The
first three points come from [a maintainer's review](../../accident_story.md#12-07-an-aiter-maintainers-review).

- **Look before writing a kernel.** Search open PRs, drafts included. If one
  already does the job, contribute to it (for example, shapes or config rows)
  instead of adding a parallel kernel.
- **Prefer extending an existing kernel.** A PR that adds a kernel must
  explain in detail why no existing kernel works and why the existing one is
  not extended (for example, as a constexpr mode).
- **Tests reach what nothing else reaches.** Do not add configuration-checking
  tests (which row, tile or launch value gets selected). Add a test only for
  behavior the existing suites cannot reach, such as a corner case or a path no
  existing test selects, and say which in the PR body.
- **Public text is platform-free** (user rule). Bodies, commit messages, code
  comments and replies give relative results and the arch (for example
  `gfx1250`) only: no box or host names, firmware or MC configuration, power
  caps, partition modes, clocks, product-coded image tags, absolute timings or
  competitor numbers, and no internal names (bench dirs, request IDs, agent
  names). GitHub keeps edit history, so get this right before posting.
- **Draft status means something.** Say in the body why a PR is a draft. Close
  or withdraw a PR only with the user's agreement.

**Review from the project's perspective before filing**, not only our goal
([why](../../accident_story.md#reviews-that-confirmed-only-our-goal)). Brief reviewers with the diff, not our conclusion,
and with the target repo's own review guidance:

- SGLang: `.claude/rules/` (for example `modify-component-must-read`,
  `unit-test-admission`, `no-getattr-defensive`, `kernel-benchmark`), the
  `.agents/skills/` those rules name (`env-var-conventions`,
  `large-class-style`, `write-sglang-test`, `kl-consistency-test`), and
  `docs/docs/developer_guide/` (contribution and quantization guides).
- AITER: `.claude/skills/review-pr/` (its `prompts/worker.md` checklist),
  `aiter-op-test`, `aiter-config-shape`, `.github/instructions/` and
  `CONTRIBUTE.md`.

Every review covers the blast radius: search all callers of each changed field
or symbol, name the model families and modes that share the touched path, and
flag any change of default behavior or numerics.

**Validate in proportion, by sampling.** Do not try to cover every arch, model
and mode; much hardware (MI300, booked MI350, MI450 without upstream CI) is not
at hand. Instead:

- Run the touched area's registered tests that our hardware can run, plus a
  few randomly sampled other models, modes or shapes from the blast radius.
- Prefer one simple check that could fail over many that cannot: a test must
  fail if the change were reverted, and its reference must not be a twin of the
  code under test.
- Where numerics change, add one small accuracy sample that matches the risk
  (for example, long context for attention numerics). Repeat on/off arms a few
  times and report the spread.
- State what was not covered (archs, models, modes) in the body rather than
  blocking on it; keep the PR a draft while a known gap matters.
