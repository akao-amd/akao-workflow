//! `oaka doctor`: read-only checks of what compiled scripts need in this worker.  Each line
//! is `ok`, `warn` or `FAIL` with the fix; any FAIL makes the command fail.

use crate::compile::infx_root;
use crate::profile::{Arg, Engine, Library, Profile, ROUTER_BINARY, ROUTER_MODULE};
use crate::stack;
use crate::sys;
use anyhow::{bail, Result};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The checks, printed as they run, or kept for one JSON document at the end.
#[derive(Default)]
struct Report {
    json: bool,
    failed: usize,
    checks: Vec<serde_json::Value>,
}

impl Report {
    fn add(&mut self, status: &str, what: &str, detail: &str) {
        if self.json {
            self.checks
                .push(serde_json::json!({ "status": status, "check": what, "detail": detail }));
        } else {
            println!(
                "{:<5} {what:<11} {detail}",
                if status == "fail" { "FAIL" } else { status }
            );
        }
    }
    fn ok(&mut self, what: &str, detail: impl AsRef<str>) {
        self.add("ok", what, detail.as_ref());
    }
    fn warn(&mut self, what: &str, detail: impl AsRef<str>) {
        self.add("warn", what, detail.as_ref());
    }
    fn fail(&mut self, what: &str, detail: impl AsRef<str>) {
        self.add("fail", what, detail.as_ref());
        self.failed += 1;
    }
}

/// The first executable `name` on PATH.
fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")?
        .to_str()?
        .split(':')
        .map(|d| Path::new(d).join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Capture successful command stdout with extra environment.  Run from `/`:
/// `python3 -c` puts the working directory first on sys.path.  A same-named checkout
/// (e.g. the artifact root's `repos/sglang/`) would shadow an editable install's meta-path
/// finder as a namespace package with no origin, making an installed engine appear missing
/// ("no engines", 0002 on d21-02).
fn output(argv: &[&str], env: &[(&str, &str)]) -> Option<String> {
    let out = Command::new(argv[0])
        .args(&argv[1..])
        .current_dir("/")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn run(lib: &Library, json: bool) -> Result<()> {
    let mut r = Report {
        json,
        ..Report::default()
    };
    check_library(&mut r, lib);
    check_stacks(&mut r, lib);

    match sys::gpus() {
        Some(g) if !g.is_empty() => {
            let from = if std::env::var_os("OAKA_GPUS").is_some() {
                " (from OAKA_GPUS)"
            } else {
                ""
            };
            r.ok(
                "gpus",
                format!("{} x {}{from}", g.len(), sys::arch().unwrap_or_else(|| g.join(","))),
            )
        }
        _ => r.fail(
            "gpus",
            "no GPUs visible: neither /sys/class/kfd (AMD) nor nvidia-smi (NVIDIA) shows one; \
             check the container's --device (AMD) or --gpus (NVIDIA) flags",
        ),
    }

    check_gpu_index(&mut r);

    match sys::rocm() {
        Some((v, from)) => r.ok("rocm", format!("{v} (from {from})")),
        None if sys::arch().is_some_and(|a| sys::is_nvidia(&a)) => {
            r.ok("rocm", "none needed: NVIDIA GPUs (profiles target their sm_* arch)")
        }
        None => r.warn(
            "rocm",
            "version unknown: no .info/version under $ROCM_PATH, $ROCM_HOME or /opt/rocm; \
             profiles whose arch names a ROCm version will not check (set OAKA_ROCM)",
        ),
    }

    for tool in ["bash", "python3"] {
        if which(tool).is_none() {
            r.fail(tool, "not on PATH; every compiled script needs it");
        }
    }
    if output(&["ps", "-eo", "pid="], &[]).is_some() {
        r.ok(
            "ps",
            "process inspection available for akao init's advisory refresh check",
        );
    } else {
        r.warn(
            "ps",
            "not usable; akao init cannot inspect serving processes (install procps)",
        );
    }
    check_pidfd(&mut r);

    let infx = infx_root();
    if !Path::new(&infx).join("infx/bench").is_dir() {
        r.fail(
            "inferencex",
            format!("{infx} missing; akao init clones it (or git clone InferenceX there)"),
        );
    } else if output(
        &["python3", "-c", "import infx.bench.fixed_seq"],
        &[("PYTHONPATH", &infx)],
    )
    .is_none()
    {
        r.fail(
            "inferencex",
            format!("python3 cannot import infx.bench.fixed_seq from {infx}"),
        );
    } else {
        let head = output(&["git", "-C", &infx, "log", "-1", "--format=%h %cs"], &[]).unwrap_or_else(|| "?".into());
        r.ok("inferencex", format!("{infx} at {head}"));
        check_trace_client(&mut r, &infx);
    }

    check_engines(&mut r, lib);
    check_pd(&mut r, lib);

    match std::env::var("AKAO_ARTIFACT_ROOT") {
        Err(_) => r.warn(
            "artifacts",
            "AKAO_ARTIFACT_ROOT is not set: this container predates it, so its root is its working \
             directory (where `docker exec` starts; the controller names it), not a path derived from \
             today's week.  To pin one: on the console, docker --context <nick> rm -f akao_<name>, then \
             akao init (/root and /<year> are bind mounts and survive; installs into the image do not)",
        ),
        Ok(v) => match sys::artifact_root() {
            Some(root) if root.is_dir() => r.ok("artifacts", root.display().to_string()),
            Some(root) => r.warn(
                "artifacts",
                format!("AKAO_ARTIFACT_ROOT={} does not exist", root.display()),
            ),
            None => r.warn(
                "artifacts",
                format!("AKAO_ARTIFACT_ROOT={v} is not an absolute path; ignored"),
            ),
        },
    }

    // The worker's clone of akao-workflow: its skill, and where it fixes the tools.
    let repo = std::env::var("AKAO_REPO_ROOT")
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "/root/akao-workflow".into());
    if Path::new(&repo).join("skills/worker/SKILL.md").is_file() {
        let head = output(&["git", "-C", &repo, "log", "-1", "--format=%h %cs"], &[]).unwrap_or_else(|| "?".into());
        r.ok("repo", format!("{repo} at {head}"));
    } else {
        r.warn(
            "repo",
            format!("no akao-workflow clone at {repo} (the worker skill lives there); akao init ships one"),
        );
    }

    match which("sgl-eval") {
        Some(p) => r.ok("sgl-eval", p.display().to_string()),
        None => r.warn(
            "sgl-eval",
            "not on PATH; gsm8k clients will fail (akao init installs it; else pip install sgl-eval, never sglang[test])",
        ),
    }
    match which("oaka") {
        Some(p) => r.ok("oaka", p.display().to_string()),
        None => r.warn(
            "oaka",
            "not on PATH; akao init links $AKAO_REPO_ROOT/oaka/bin/oaka to /usr/local/bin",
        ),
    }

    if json {
        let out = serde_json::json!({ "ok": r.failed == 0, "checks": r.checks });
        println!("{}", serde_json::to_string_pretty(&out)?);
    }
    if r.failed > 0 {
        bail!("{} check(s) failed", r.failed);
    }
    Ok(())
}

/// Check InferenceX interfaces used by scripts/trace_point.py, which runs the client
/// in-process and wraps its request function.  Renames break trace clients only, so warn.
fn check_trace_client(r: &mut Report, infx: &str) {
    const PROBE: &str = "import importlib.util\n\
from infx.bench.fixed_seq import Point, client_argv\n\
from infx.bench_serving import backend_request_func as b\n\
b.ASYNC_REQUEST_FUNCS['vllm'], b.RequestFuncOutput\n\
src = open(importlib.util.find_spec('infx.bench_serving.benchmark_serving').origin).read()\n\
assert '/start_profile' in src, 'benchmark_serving has no --profile hook (/start_profile)'\n";
    match Command::new("python3")
        .args(["-c", PROBE])
        .current_dir("/") // as `output`
        .env("PYTHONPATH", infx)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
    {
        Ok(o) if o.status.success() => r.ok("trace", "InferenceX's client has what trace clients wrap"),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let last = err.lines().last().unwrap_or("").trim().to_string();
            r.warn(
                "trace",
                format!(
                    "trace clients cannot wrap InferenceX's client ({last}); they need fixed_seq.Point/client_argv, \
                     backend_request_func.ASYNC_REQUEST_FUNCS/RequestFuncOutput and benchmark_serving's --profile hook"
                ),
            )
        }
        Err(e) => r.warn("trace", format!("python3: {e}")),
    }
}

/// step.sh uses pidfds to own servers by identity (scripts/server_processes.py, run as
/// `python3 -I -S`).  Both python3 and the kernel must support them; otherwise no server starts.
fn check_pidfd(r: &mut Report) {
    const PROBE: &str = "import os, signal\n\
fd = os.pidfd_open(os.getpid())\n\
signal.pidfd_send_signal(fd, 0)\n";
    match Command::new("python3").args(["-I", "-S", "-c", PROBE]).output() {
        Ok(o) if o.status.success() => r.ok("pidfd", "python3 and the kernel have pidfds (server ownership)"),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let last = err.lines().last().unwrap_or("").trim().to_string();
            r.fail(
                "pidfd",
                format!(
                    "python3 cannot use pidfds ({last}); step.sh cannot own its servers and starts none: \
                     needs Python >= 3.9 on Linux >= 5.3"
                ),
            )
        }
        Err(e) => r.fail("pidfd", format!("python3: {e}")),
    }
}

/// Plans, HIP_VISIBLE_DEVICES and oaka use HIP GPU order (KFD nodes); amd-smi uses PCI order.
/// Show the mapping when they differ: "is GPU 7 free?" in amd-smi may refer to another card.
fn check_gpu_index(r: &mut Report) {
    if std::env::var_os("OAKA_GPUS").is_some() {
        return;
    }
    let (Some(nodes), Some(list)) = (sys::gpu_nodes(), output(&["amd-smi", "list"], &[])) else {
        return;
    };
    let amd = sys::amd_smi_index(&nodes, &sys::amd_smi_nodes(&list));
    if amd.iter().enumerate().all(|(i, a)| *a == Some(i as u32)) {
        return r.ok("gpu index", "amd-smi numbers the GPUs as plans do (HIP order)");
    }
    let show = |a: &Option<u32>| a.map(|g| g.to_string()).unwrap_or_else(|| "?".into());
    let pairs: Vec<String> = amd
        .iter()
        .enumerate()
        .map(|(i, a)| format!("{i}={}", show(a)))
        .collect();
    r.warn(
        "gpu index",
        format!(
            "plan GPU (HIP) = amd-smi GPU: {}; check a plan GPU's use by its amd-smi number",
            pairs.join(" ")
        ),
    );
}

/// Where `program` is on PATH (an executable file), or None; None for an empty name.
fn path_origin(program: &str) -> Option<String> {
    if program.is_empty() {
        return None;
    }
    if program.contains('/') {
        let p = Path::new(program);
        return (p.is_file() && p.metadata().ok()?.permissions().mode() & 0o111 != 0).then(|| program.to_string());
    }
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join(program))
            .find(|p| {
                p.is_file()
                    && p.metadata()
                        .map(|m| m.permissions().mode() & 0o111 != 0)
                        .unwrap_or(false)
            })
            .map(|p| p.display().to_string())
    })
}

/// Where python3 finds a package (without importing it), or None.
fn module_origin(module: &str) -> Option<String> {
    let find =
        format!("import importlib.util as u; s = u.find_spec({module:?}); print(s.origin if s and s.origin else '')");
    output(&["python3", "-c", &find], &[]).filter(|o| !o.is_empty())
}

/// Where python3 finds an engine's package (without importing it), or None.
fn engine_origin(engine: Engine) -> Option<String> {
    let origin = module_origin(engine.module())?;
    match engine {
        // `atom` is a common name: it must be the one with ATOM's OpenAI server.
        Engine::Atom => Path::new(&origin)
            .with_file_name("entrypoints/openai_server.py")
            .is_file()
            .then_some(origin),
        _ => Some(origin),
    }
}

/// Detect serving engines available to python3.  One suffices; warn if a profile targeting
/// this machine needs a missing engine.
fn check_engines(r: &mut Report, lib: &Library) {
    let (arch, rocm) = (sys::arch(), sys::rocm().map(|(v, _)| v));
    let wanted: Vec<(String, Engine)> = lib
        .list()
        .unwrap_or_default()
        .iter()
        .filter_map(|n| lib.resolve(n).ok())
        .filter(|p| p.fits(arch.as_deref(), rocm.as_deref()))
        .map(|p| (p.name, p.engine))
        .collect();
    let mut found = 0;
    for engine in Engine::ALL {
        let users: Vec<&str> = wanted
            .iter()
            .filter(|(_, e)| *e == engine)
            .map(|(n, _)| n.as_str())
            .collect();
        match engine_origin(engine) {
            Some(origin) if engine == Engine::Vllm && which("vllm").is_none() => {
                found += 1;
                r.warn("vllm", format!("{origin}, but no `vllm` on PATH to serve with"));
            }
            Some(origin) => {
                found += 1;
                r.ok(engine.as_str(), origin);
            }
            None if !users.is_empty() => r.warn(
                engine.as_str(),
                format!(
                    "python3 cannot find {}; profiles {} use it",
                    engine.module(),
                    users.join(" ")
                ),
            ),
            None => {}
        }
    }
    if found == 0 {
        r.fail(
            "engines",
            "python3 finds none of sglang, vllm, atom: no server can start in this container",
        );
    }
}

/// Check `[pd]` prerequisites besides SGLang: a router and Mooncake when used for KV
/// transfer (SGLang's default).  Report what is found; warn when a PD profile targeting
/// this machine needs a missing dependency.
fn check_pd(r: &mut Report, lib: &Library) {
    let (arch, rocm) = (sys::arch(), sys::rocm().map(|(v, _)| v));
    let pd: Vec<Profile> = lib
        .list()
        .unwrap_or_default()
        .iter()
        .filter_map(|n| lib.resolve(n).ok())
        .filter(|p| p.pd.is_some() && p.fits(arch.as_deref(), rocm.as_deref()))
        .collect();
    let mooncake = |p: &&Profile| match p.arg("disaggregation-transfer-backend") {
        None => true,
        Some(Arg::Value(v)) => v == "mooncake",
        Some(_) => false,
    };
    let names = |users: &[&Profile]| users.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" ");
    // The router: either one will do (router.sh runs the sgl-router binary when it finds it, as
    // OAKA_SGL_ROUTER names it, else the Python sglang_router).
    let binary = std::env::var("OAKA_SGL_ROUTER").unwrap_or_else(|_| ROUTER_BINARY.to_string());
    let users: Vec<&Profile> = pd.iter().collect();
    match (path_origin(&binary), module_origin(ROUTER_MODULE)) {
        (Some(bin), _) => r.ok("pd router", bin),
        (None, Some(origin)) => r.ok("pd router", origin),
        (None, None) if !users.is_empty() => r.warn(
            "pd router",
            format!(
                "neither {} on PATH nor python3's {ROUTER_MODULE}; PD profiles {} use one",
                if binary.is_empty() {
                    ROUTER_BINARY
                } else {
                    binary.as_str()
                },
                names(&users)
            ),
        ),
        (None, None) => {}
    }
    let users: Vec<&Profile> = pd.iter().filter(mooncake).collect();
    match module_origin("mooncake") {
        Some(origin) => r.ok("pd mooncake", origin),
        None if !users.is_empty() => r.warn(
            "pd mooncake",
            format!("python3 cannot find mooncake; PD profiles {} use it", names(&users)),
        ),
        None => {}
    }
}

fn check_library(r: &mut Report, lib: &Library) {
    if !lib.profiles_dir().is_dir() {
        r.fail(
            "library",
            format!(
                "{} missing; the library is the oaka/ dir of the akao-workflow clone, which akao init ships",
                lib.profiles_dir().display()
            ),
        );
        return;
    }
    let names = match lib.list() {
        Ok(n) => n,
        Err(e) => return r.fail("library", format!("{e:#}")),
    };
    let broken: Vec<String> = names
        .iter()
        .filter_map(|n| lib.resolve(n).err().map(|e| format!("{e:#}")))
        .collect();
    if broken.is_empty() {
        r.ok("library", format!("{}: {} profiles", lib.root.display(), names.len()));
    } else {
        r.fail("library", broken.join("; "));
    }
}

/// Validate stacks.toml and each package's local git repo; report the module's current
/// import location and what oaka last installed.
fn check_stacks(r: &mut Report, lib: &Library) {
    let path = stack::path(lib);
    if !path.exists() {
        return r.warn("stacks", format!("no {}: plans cannot use [stack]", path.display()));
    }
    let stacks = match stack::load(lib) {
        Ok(s) => s,
        Err(e) => return r.fail("stacks", format!("{e:#}")),
    };
    r.ok("stacks", format!("{}: {}", path.display(), stacks.names().join(" ")));
    let state = match std::env::var("OAKA_STACK_STATE") {
        Ok(s) if !s.is_empty() => Some(PathBuf::from(s)),
        _ => output(
            &[
                "python3",
                "-c",
                "import sysconfig; print(sysconfig.get_paths()['purelib'])",
            ],
            &[],
        )
        .map(|sp| Path::new(&sp).join(".oaka-stack")),
    };
    for (name, p) in &stacks.packages {
        let what = format!("stack {name}");
        if output(&["git", "-C", &p.repo, "rev-parse", "--git-dir"], &[]).is_none() {
            r.warn(
                &what,
                format!(
                    "repo {} is not a git checkout here; plans need an existing tree",
                    p.repo
                ),
            );
            continue;
        }
        let find = format!(
            "import importlib.util as u; s = u.find_spec({:?}); print(s.origin if s else '')",
            p.module
        );
        let origin = output(&["python3", "-c", &find], &[]).unwrap_or_default();
        let installed = state
            .as_ref()
            .and_then(|s| std::fs::read_to_string(s.join(name).join("installed")).ok())
            .map(|l| format!("; oaka last installed {}", l.trim()))
            .unwrap_or_default();
        let archs = p.archs();
        let recipes = if archs.is_empty() {
            "any GPU arch".to_string()
        } else {
            archs.join(" ")
        };
        let line = format!(
            "{} imports from {}{installed}; recipes: {recipes}",
            p.module,
            if origin.is_empty() { "nowhere" } else { &origin }
        );
        match sys::arch() {
            Some(a) if !archs.is_empty() && !archs.contains(&a.as_str()) => {
                r.warn(&what, format!("{line}; none for this machine's {a}"))
            }
            _ => r.ok(&what, line),
        }
    }
    check_cargo(r, &stacks);
}

/// Check cargo for recipes that build Rust (SGLang's rust_extensions).  A fresh container
/// home lacks it, causing installation to fail after Triton's and AITER's long builds
/// (d21-04, 12-01).  Recipes search PATH and ~/.cargo/bin (rustup's location).
fn check_cargo(r: &mut Report, stacks: &stack::Stacks) {
    let users: Vec<&str> = stacks
        .packages
        .iter()
        .filter(|(_, p)| match &p.install {
            stack::Install::Any(s) => s.contains("cargo"),
            stack::Install::ByArch(t) => t.values().any(|s| s.contains("cargo")),
        })
        .map(|(n, _)| n.as_str())
        .collect();
    if users.is_empty() {
        return;
    }
    let rustup = std::env::var_os("HOME")
        .map(|h| Path::new(&h).join(".cargo/bin/cargo"))
        .filter(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        });
    match which("cargo").or(rustup) {
        Some(p) => r.ok("cargo", p.display().to_string()),
        None => r.warn(
            "cargo",
            format!(
                "neither on PATH nor in ~/.cargo/bin; [stack.{}] cannot install (akao init installs rustup; \
                 else curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y)",
                users.join("], [stack.")
            ),
        ),
    }
}
