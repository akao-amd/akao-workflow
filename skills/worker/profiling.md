# Profiling: capture GPU traces of a point

Read this when a task requests Chrome/Perfetto traces of served prefill or decode
kernels, not just throughput. Here, *profile* means the SGLang GPU profiler
(`/start_profile`), not an oaka server recipe. This procedure was agreed with the user
(ww42).

## Capture the measured burst, not warm-up

InferenceX warms up with `2 × conc` copies of one prompt. Arming before the point
captures that warm-up: one prompt, few MoE experts, shortest KV. The trace looks valid
but represents the wrong traffic.

Time capture from **benchmark_serving's own `--profile` hook**. It fires after warm-ups
finish and immediately before the measured burst
(`infx/bench_serving/benchmark_serving.py`, `if profile:`).

## Use a trace client

Use `[[client]] kind = "trace"` with `server`, `isl_osl`, `conc` and `range_ratio`
(`oaka/README.md`). It keeps the warm run, traces, capture steps in `state.json`,
request/arm completion counts in `record.json`, and `captures.csv` in the task dir.

Run a separate trace plan **after** the throughput sweep. Oaka owns
`SGLANG_PROFILE_V2=1` and the local `SGLANG_ADMIN_API_KEY` on the profiled server;
both are oaka's settings, not profile overrides.
Newer SGLang requires the admin key for `/start_profile`. `oaka check`
flags fixed-seq numbers taken from a profiled server.

Do not write a separate driver. If the task needs an unsupported window, step count
or mixed capture, stop and describe the oaka change needed. Exit 3 means a point is
still incomplete after three passes. Exit 1 at the probe means the SGLang revision's
profiler rules changed; no trace was taken. For hang investigations, the explicit
[skip-warm exception](../../oaka/README.md#gpu-traces) preserves capture policy,
marks results OFFSPEC and supplies no throughput measurement.

## Standard capture

- **Warm run, flush, profiled pass: one server.** Run the compiled point first; its
  tok/s supplies the point's number. Then `POST /flush_cache`. Benchmark_serving uses
  `--seed 0`, so the profiled pass repeats those prompts; without flushing, prefill
  becomes radix-cache hits (`toks≈1`).
- **Start at 50% completion**, counted by the client. A fixed delay drifts with the
  point and trace stalls. "After the first wave" is not equivalent: at
  `range_ratio = 0.8`, wave 2 still starts almost in step.
- **Separate prefill and decode traces, 10 steps each.** Re-arm decode until one
  capture contains 10 clean `DECODE` steps at `bs = conc`, or more if `decode_steps`
  requests it. `prefill_steps = 0` disables prefill capture. Keep short decode captures,
  marked unused. Re-arm prefill until captures total >= 10 `EXTEND` steps; each
  steady-state capture usually holds 1–3 newly admitted requests' steps (`bs=1`,
  about ISL tokens). Never patch the profiler.
- **Stop arming at 85% completion.** At `N − conc` done (90% for InferenceX's
  `10 × conc` prompts), no new request is admitted and the batch shrinks. If capture is
  incomplete, flush and start another profiled pass, arming again at 50%. If a capture
  remains armed after the burst, trigger it with a throwaway request and mark it unused;
  otherwise it would capture the next pass's warm-up.
- **Send SGLang's default options explicitly** in every `/start_profile`:
  `"with_stack": true, "record_shapes": false, "activities": ["CPU", "GPU"]`.
  Stack-off/shapes-on would reduce trace size and stalls, but is not the adopted policy.
- **Use InferenceX's client**: `client_argv(Point)` plus only `--profile`, in-process
  with its request function wrapped. Intercept the hook's `/start_profile` to start the
  completion count; do not forward its `merge_profiles: true`, which fails V2's
  assertion. Drop its `/stop_profile`. The `trace` line in `oaka doctor` checks the
  InferenceX interfaces being wrapped.
- **Collect, verify, deliver.** Supply the traces and their record. Do not add kernel
  breakdowns or comparisons unless requested; briefly mention anything notable.
- Skip gsm8k only when the same recipe and image already passed it; name that run.

## Profiler V2

Use `SGLANG_PROFILE_V2=1` so captures respect stages. V1's by-stage profiler ignores `profile_stages`;
a prefill inside a decode capture can overwrite the prefill trace
([V1 overwrite](../../accident_story.md#profiler-v1-overwrite)).

Before any run, the trace client's `scripts/trace_probe.py` checks the live server's
rules (`ProfileManager`, `srt/utils/profile_utils.py`; read at SGLang d1357bf87b) and
verifies that GPU kernels are recorded. Torch 2.12 / ROCm 10.1 records CPU only unless
SGLang includes sgl-project/sglang#44292: child processes must inherit
`ROCPROFILER_REGISTER_LIBRARY`
([CPU-only traces](../../accident_story.md#ww43-cpu-only-traces)).

V2's checked rules:
- A capture ends at the first stage change: prefill at the next decode step, decode at
  the next prefill. Without `--enable-mixed-chunk`, each step is one stage.
- `num_steps = N` records N + 1 steps; send 9 for 10.
- By-stage only: `profile_by_stage` is true; `start_step` and `merge_profiles` are unset.
  Other combinations assert. Plain `/start_profile` raises `NotImplementedError`;
  there is no mixed window.
- Never arm during a capture: scheduler-side `configure()` asserts that none is running.
- Files are named
  `<profile_prefix>-<profile_id>-TP-<rank>-<prefill|decode>.trace.json.gz`.

Fields and rules vary by SGLang revision. If the probe fails, read the source and
report the change; any driver fix belongs in oaka.

## Verify every trace

Inspect step spans, not filenames. The trace client counts them in `state.json` and
`captures.csv`; independently spot-check several files.

Count **CPU** `user_annotation` spans only. GPU `gpu_user_annotation` spans are one
per step on ROCm, but can split one step into many spans on CUDA. Do not halve a plain `grep` count
([span counts](../../accident_story.md#ww43-cuda-span-counts)).

```bash
zcat <trace>.trace.json.gz | python3 -I -c 'import json, sys, collections; print(collections.Counter(
    e["name"] for e in json.load(sys.stdin)["traceEvents"]
    if e.get("cat") == "user_annotation" and e.get("name", "").startswith("step[")))'
```

Expected spans:
- Prefill: `EXTEND bs=1` (occasionally 2), with `toks` varying from
  `range_ratio`·ISL to ISL across captures. Longer-than-chunk prompts produce one step
  per chunk: 8k/1k with chunk size 3072 gives `toks=3072`, `3072`, then the remainder.
  Identical counts indicate the repeated warm-up prompt; `toks=1` indicates a cache
  hit from a missed flush.
- Decode: 10 `DECODE` steps at `bs = conc`.

## Report

Always state: **a profiled pass is not a performance measurement**. Each trace stalls
the scheduler for seconds, distorting throughput and TTFT. Quote kernel times from
traces and tok/s from the warm run. Report passes, captures, steps, and the number of
short decode captures.
