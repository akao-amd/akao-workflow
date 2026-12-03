# Mirror workers: reproduce an InferenceX config

Read this when the controller assigns a mirror task: `akao mirror` initialized the
worker with an InferenceX entry's image.

Start with `<root>/mirror/<entry>@<sha>/MIRROR.md`. Its siblings are `entry.yaml` and
`recipes/`, which define the server at that InferenceX revision. Do not assume the
image contains SGLang.

Dashboard mirrors also include `dashboard/`: measured rows and a log per server.
The argument line shown in MIRROR.md records what actually ran. If it disagrees with
the recipe, follow the log and explain the difference in the profile's provenance.

1. **Identify the environment.** Run `oaka doctor` for GPUs, ROCm and engines.
   Locate the entry model's weights (its HF ID), usually under `/model`.
   Never download weights without asking.
2. **Translate the recipe** into profile `<model>/infx-<entry>`. Set `engine` to the
   entry's framework; copy `[env]`/`[args]` from the recipe. Set `arch` to this GPU
   architecture and include ROCm when the image's version matters.
   Record provenance in `#` comments, never a path field: entry, InferenceX SHA,
   recipe file, and every omitted line with its reason.
   - Use long-form flags. `-tp` belongs to oaka;
     `--kv_cache_dtype fp8` becomes `kv_cache_dtype = "fp8"`.
     Encode vllm's `-cc.a.b=X` and other structured values as one JSON string:
     `compilation-config = '{"a": {"b": X}}'`.
   - Per-point calculations (such as `--max-model-len` by ISL or EP when ep > 1)
     and srt `override_*` / `zip_override_*` blocks are **per-point server settings**.
     Put each distinct setting in a `[variant.<v>]` table in the entry's profile file
     (`<model>/infx-<entry>:<v>`), with its own measurement plan. Never put a list into
     one flag.
   - Model, tp and port flags belong to the plan; oaka rejects them in profiles.
3. **Prove the setup on one small fixed-seq point.** Use the smallest ISL/OSL and its lowest
   concurrency, with gsm8k as the accuracy gate where sgl-eval is installed.
4. **Run the entry's points.** Use one plan per server setting; take `isl_osl` and
   `conc` from MIRROR.md and `range_ratio` from the recipe (0.8 unless specified).
5. **Report each point** with its numbers, profile, dashboard reference when available
   (MIRROR.md's "Measured on the dashboard" table), and comparability.
   A point is **not comparable** if MIRROR.md lists unsupported client behavior
   (chat-templated prompts or flags such as `--trust-remote-code`), data parallelism,
   or a setup script you did not run. State the reason beside the number; never
   adjust the plan to hide it. For a required setup script or missing package, stop
   and ask rather than inventing setup steps.
6. **Keep the profile.** `oaka profile save` writes into your clone's `oaka/profiles/`.
   Commit and hand it over under the main skill's "Fixing the tools" rules:
   a patch by default, or a push when the user requests it.
