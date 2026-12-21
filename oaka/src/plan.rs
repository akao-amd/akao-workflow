//! `plan.toml` in a Work Directory, its validation, and `plan.lock.toml`.

use crate::profile::{targets_text, Arg, Engine, Library, Profile, Role, Target};
use crate::stack::{self, Stacks};
use crate::sys;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use toml::Table;

pub const PLAN: &str = "plan.toml";
pub const LOCK: &str = "plan.lock.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default, rename = "server")]
    pub servers: Vec<ServerSpec>,
    #[serde(default, rename = "client")]
    pub clients: Vec<ClientSpec>,
    /// Packages from the library's stacks.toml to install from a tree before the servers.
    #[serde(default)]
    pub stack: BTreeMap<String, StackSpec>,
    /// Keep the servers' compile caches after a step (to scan the kernels they built) instead of
    /// deleting them; they stay in the artifact root's misc/ (compile::cache_dir).
    #[serde(default)]
    pub keep_caches: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackSpec {
    /// A git worktree of the package's repo; created from it when missing.
    pub tree: String,
    /// One revision.  None with no commits/bisect: install the tree as it is.
    pub commit: Option<String>,
    /// The whole plan runs once per revision, in order (A-B-A: [A, B, A]).
    pub commits: Option<Vec<String>>,
    /// `git bisect run` over good..bad, with the plan's gates as the verdict.
    pub bisect: Option<BisectSpec>,
    pub clean: Option<CleanWhen>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BisectSpec {
    pub good: String,
    pub bad: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CleanWhen {
    /// Keep caches: what A-B-A needs, since a cache reused across commits must show up.
    Never,
    /// Delete the package's clean paths before every install.
    BeforeInstall,
}

impl CleanWhen {
    pub fn as_str(self) -> &'static str {
        match self {
            CleanWhen::Never => "never",
            CleanWhen::BeforeInstall => "before-install",
        }
    }
}

/// One package of the plan's stack, resolved against stacks.toml.
#[derive(Debug)]
pub struct StackPkg {
    pub name: String,
    pub tree: String,
    /// The install recipe for the plan's GPU arch.
    pub install: String,
    /// The fixed revision, or None for "the tree as it is" (and for the varying package).
    pub commit: Option<String>,
    pub clean: CleanWhen,
}

/// How the stack varies over the run.
#[derive(Debug, PartialEq)]
pub enum Vary {
    /// One stack (or none): the plan runs once.
    No,
    /// The plan runs once per revision of `package`.
    Commits { package: String, commits: Vec<String> },
    /// `git bisect run` over good..bad of `package`.
    Bisect { package: String, good: String, bad: String },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerSpec {
    pub name: String,
    pub profile: String,
    #[serde(default)]
    pub gpus: Vec<u32>,
    pub model: Option<String>,
    pub port: Option<u16>,
    #[serde(default)]
    pub env: Table,
    #[serde(default)]
    pub args: Table,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum ClientSpec {
    /// sgl-eval GSM8K; the run stops when the score is below min_score.
    #[serde(rename = "gsm8k")]
    Gsm8k {
        server: String,
        #[serde(default)]
        thinking: bool,
        #[serde(default = "default_min_score")]
        min_score: f64,
        /// Smoke subset: N questions only (sgl-eval --num-examples); default all.
        #[serde(default)]
        num_examples: Option<u32>,
    },
    /// InferenceX fixed-sequence-length throughput points.
    #[serde(rename = "fixed-seq")]
    FixedSeq {
        server: String,
        isl_osl: Vec<[u32; 2]>,
        conc: Vec<u32>,
        #[serde(default = "default_range_ratio")]
        range_ratio: f64,
        /// Runs per point on the same server.  Only the first is scored in summary.csv,
        /// the gate and compare.csv; later runs remain raw result data.
        #[serde(default = "default_repeats")]
        repeats: u32,
        off_spec: Option<OffSpec>,
        /// Gate: every point's output tok/s (its first run) must reach this.
        min_output_tok_s: Option<f64>,
        /// Clients sharing this lockstep name start each run of each point together,
        /// measuring servers under each other's load.
        lockstep: Option<String>,
    },
    /// SGLang GPU traces of fixed-seq points' steady state (profiler V2, by stage): per point a
    /// warm run, then cache-flushed profiled passes until one clean decode capture and enough
    /// prefill steps are on disk.  The capture policy is fixed, like fixed-seq's client policy.
    #[serde(rename = "trace")]
    Trace {
        server: String,
        isl_osl: Vec<[u32; 2]>,
        conc: Vec<u32>,
        #[serde(default = "default_range_ratio")]
        range_ratio: f64,
        /// DECODE steps required in the clean decode capture (default 10).
        /// Separate from prefill_steps: a prefill capture ends at the next decode step.
        #[serde(default = "default_decode_steps")]
        decode_steps: u32,
        /// Total EXTEND steps required across prefill captures (default 10).
        /// 0 means decode traces only: neither the probe nor the passes arm prefill captures.
        #[serde(default = "default_prefill_steps")]
        prefill_steps: u32,
        /// `{ skip_warm = true }`: no warm run (hang hunts, long contexts); results OFFSPEC.
        off_spec: Option<OffSpec>,
    },
}

/// Default decode capture length unless overridden by the plan.
pub const DEFAULT_DECODE_STEPS: u32 = 10;

fn default_decode_steps() -> u32 {
    DEFAULT_DECODE_STEPS
}

fn default_prefill_steps() -> u32 {
    10
}

/// Deviations from the InferenceX client policy.  Results are marked OFFSPEC.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffSpec {
    /// InferenceX uses 10 prompts per unit of concurrency (fixed-seq only).
    pub prompts_per_conc: Option<u32>,
    /// Trace only: skip the per-point warm run and start profiled passes directly.
    /// Useful for hang hunts or long contexts with hours-long warm runs; no throughput is scored.
    pub skip_warm: Option<bool>,
}

fn default_min_score() -> f64 {
    0.90
}
fn default_range_ratio() -> f64 {
    0.8
}
/// Default to one run: score the same window InferenceX publishes, one burst with full
/// prefill after the client's warmup.  Later runs are not equivalent: with prefix caching,
/// they resend run 1's seeded prompts and skip their prefill.
fn default_repeats() -> u32 {
    1
}

pub const PROMPTS_PER_CONC: u32 = 10;

impl ClientSpec {
    pub fn server(&self) -> &str {
        match self {
            ClientSpec::Gsm8k { server, .. }
            | ClientSpec::FixedSeq { server, .. }
            | ClientSpec::Trace { server, .. } => server,
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            ClientSpec::Gsm8k { .. } => "gsm8k",
            ClientSpec::FixedSeq { .. } => "fixed-seq",
            ClientSpec::Trace { .. } => "trace",
        }
    }
    pub fn lockstep(&self) -> Option<&str> {
        match self {
            ClientSpec::FixedSeq { lockstep, .. } => lockstep.as_deref(),
            ClientSpec::Gsm8k { .. } | ClientSpec::Trace { .. } => None,
        }
    }
}

/// Require SGLang profiler V2 on every traced server: v1 ignores `profile_stages` and
/// overwrites prefill traces.  oaka owns this env setting, as it owns HIP_VISIBLE_DEVICES
/// (CUDA_VISIBLE_DEVICES on NVIDIA).
pub const PROFILER_ENV: (&str, &str) = ("SGLANG_PROFILE_V2", "1");

/// The admin key a traced server gets and the trace driver sends (`Authorization: Bearer`).
/// SGLang since sgl-project/sglang#52929 (in base1128, 460758f94e) refuses `/start_profile`
/// unless the server has an admin key (403, even with none set), and with one set it also
/// guards `/flush_cache`.  A fixed local value, not a credential: the server listens on
/// 127.0.0.1 and lives for one step.  Older SGLang ignores the variable and the header.
pub const TRACE_ADMIN_KEY: (&str, &str) = ("SGLANG_ADMIN_API_KEY", "oaka-trace-local");

impl Plan {
    /// A trace client profiles this server.
    pub fn traced(&self, server: &str) -> bool {
        self.clients
            .iter()
            .any(|c| matches!(c, ClientSpec::Trace { .. }) && c.server() == server)
    }
}

/// A server with everything resolved except its port.
#[derive(Debug)]
pub struct Server {
    pub name: String,
    /// The profile the plan names, before the plan's overrides.
    pub base: Profile,
    /// base + the plan's env/args overrides.
    pub effective: Profile,
    pub model: String,
    pub gpus: Vec<u32>,
    pub tp: u32,
    pub port: Option<u16>,
}

impl Server {
    /// The name clients must send as `model`: --served-model-name if set, else the path.
    pub fn served_name(&self) -> String {
        match self.effective.arg("served-model-name") {
            Some(Arg::Value(s)) => s.clone(),
            _ => self.model.clone(),
        }
    }

    /// A PD server's SGLang instances, `<name>.prefill0`, ..., `<name>.decode0`, ...,
    /// each with its GPU share in order; empty for other servers.
    /// Plan server names cannot contain `.`, so these generated names cannot collide.
    pub fn pd_servers(&self) -> Vec<(String, Role, Vec<u32>)> {
        let Some(pd) = &self.effective.pd else {
            return Vec::new();
        };
        let tp = self.tp as usize;
        pd.instances()
            .into_iter()
            .enumerate()
            .map(|(k, (role, i))| {
                (
                    format!("{}.{}{i}", self.name, role.as_str()),
                    role,
                    self.gpus[k * tp..(k + 1) * tp].to_vec(),
                )
            })
            .collect()
    }

    /// The ports compile gives this server, by name: its own (for a PD server, the router's:
    /// what clients use), then each PD server's, and each prefill server's bootstrap port.
    pub fn port_slots(&self) -> Vec<String> {
        let mut slots = vec![self.name.clone()];
        for (name, role, _) in self.pd_servers() {
            slots.push(name.clone());
            if role == Role::Prefill {
                slots.push(format!("{name}.bootstrap"));
            }
        }
        slots
    }
}

/// The result of `oaka check`: the plan resolved against the library and the machine.
pub struct Checked {
    pub dir: PathBuf,
    pub plan: Plan,
    pub servers: Vec<Server>,
    /// The plan's packages, in stacks.toml (= install) order.
    pub stack: Vec<StackPkg>,
    /// The GPU arch of the plan's GPUs, which picks per-arch recipes (None: unknown/mixed).
    pub arch: Option<String>,
    pub vary: Vary,
    /// The library's stacks.toml.
    pub stacks: Stacks,
    /// Non-fatal findings, e.g. a model directory that does not exist here.
    pub warnings: Vec<String>,
    /// The machine the plan was checked against.
    pub machine: Machine,
}

pub fn valid_server_name(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphanumeric())
        && c.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

pub fn load(dir: &Path) -> Result<Plan> {
    let path = dir.join(PLAN);
    if !path.exists() {
        bail!("no {} in {}; write one with `oaka draft`", PLAN, dir.display());
    }
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

/// What a plan is checked against: this container's GPUs and ROCm (None on NVIDIA).
#[derive(Debug, Default)]
pub struct Machine {
    /// GPU archs in device order (sys::gpus); None when they cannot be seen.
    pub gpus: Option<Vec<String>>,
    /// ROCm version, e.g. "10.0.0"; None when it cannot be found.
    pub rocm: Option<String>,
}

impl Machine {
    pub fn probe() -> Machine {
        Machine {
            gpus: sys::gpus(),
            rocm: sys::rocm().map(|(v, _)| v),
        }
    }

    /// NVIDIA GPUs (`sm_*`): their runtime is CUDA, not ROCm.
    pub fn nvidia(&self) -> bool {
        self.gpus.as_ref().is_some_and(|g| g.iter().any(|a| sys::is_nvidia(a)))
    }

    /// The variable that picks a server's GPUs: CUDA_VISIBLE_DEVICES on NVIDIA, else
    /// HIP_VISIBLE_DEVICES (also when the GPUs are unknown: oaka's home is AMD).
    pub fn visible_devices(&self) -> &'static str {
        if self.nvidia() {
            "CUDA_VISIBLE_DEVICES"
        } else {
            "HIP_VISIBLE_DEVICES"
        }
    }
}

/// Validate the plan in `dir`.  Every error names the field to fix.
pub fn check(dir: &Path, lib: &Library) -> Result<Checked> {
    let plan = load(dir)?;
    check_plan(dir, plan, lib, &Machine::probe())
}

pub fn check_plan(dir: &Path, plan: Plan, lib: &Library, machine: &Machine) -> Result<Checked> {
    let mut warnings = Vec::new();
    if plan.servers.is_empty() {
        bail!("the plan has no [[server]]");
    }
    let mut servers: Vec<Server> = Vec::new();
    for (i, s) in plan.servers.iter().enumerate() {
        let at = format!("server #{} ({:?})", i + 1, s.name);
        if !valid_server_name(&s.name) {
            bail!("{at}: name must match [A-Za-z0-9][A-Za-z0-9_-]*");
        }
        if servers.iter().any(|o| o.name == s.name) {
            bail!("{at}: duplicate server name");
        }
        if s.profile.is_empty() {
            let names = lib.list()?;
            bail!(
                "{at}: profile is empty; pick one of: {}",
                if names.is_empty() {
                    "<none in library>".into()
                } else {
                    names.join(" ")
                }
            );
        }
        let base = lib.resolve(&s.profile).with_context(|| at.clone())?;
        warnings.extend(base.notes.iter().map(|n| format!("{at}: profile {}: {n}", base.name)));
        let mut effective = base.clone();
        effective
            .overlay(&s.env, &s.args)
            .with_context(|| format!("{at}: env/args overrides"))?;
        let model = s
            .model
            .clone()
            .or_else(|| base.model.clone())
            .with_context(|| format!("{at}: profile {} has no model; set `model` in the server", s.profile))?;
        if !Path::new(&model).exists() {
            warnings.push(format!("{at}: model {model} does not exist on this machine"));
        }
        if s.gpus.is_empty() {
            bail!("{at}: gpus is empty; list the GPU indices this server may use, e.g. gpus = [0]");
        }
        let mut sorted = s.gpus.clone();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != s.gpus.len() {
            bail!("{at}: gpus lists a GPU twice");
        }
        // A PD profile starts several servers, each on tp GPUs of the server's, in order.
        let n = base.instances() as usize;
        let tp = match (base.tp, &base.pd) {
            (Some(tp), None) if tp as usize != s.gpus.len() => {
                bail!(
                    "{at}: profile {} pins tp = {tp} but gpus lists {}",
                    s.profile,
                    s.gpus.len()
                )
            }
            (Some(tp), Some(pd)) if tp as usize * n != s.gpus.len() => bail!(
                "{at}: profile {} runs {} prefill + {} decode servers of tp = {tp}, which need {} GPUs, \
                 but gpus lists {}",
                s.profile,
                pd.prefill.count,
                pd.decode.count,
                tp as usize * n,
                s.gpus.len()
            ),
            (None, Some(pd)) if s.gpus.len() % n != 0 => bail!(
                "{at}: profile {} runs {} prefill + {} decode servers, each on an equal share of gpus, \
                 but gpus lists {}",
                s.profile,
                pd.prefill.count,
                pd.decode.count,
                s.gpus.len()
            ),
            (Some(tp), _) => tp,
            (None, _) => (s.gpus.len() / n) as u32,
        };
        if let Some(gpus) = &machine.gpus {
            if let Some(g) = s.gpus.iter().find(|g| **g as usize >= gpus.len()) {
                match gpus.len() {
                    0 => bail!("{at}: GPU {g} does not exist; this machine has no GPUs"),
                    n => bail!("{at}: GPU {g} does not exist; this machine has {n} GPUs (0-{})", n - 1),
                }
            }
        }
        check_targets(&at, &s.profile, &base, &s.gpus, machine)?;
        for o in &servers {
            if let Some(g) = s.gpus.iter().find(|g| o.gpus.contains(g)) {
                bail!("{at}: GPU {g} is already used by server {}", o.name);
            }
        }
        if let Some(p) = s.port {
            if p < 1024 {
                bail!("{at}: port {p} is privileged");
            }
            if servers.iter().any(|o| o.port == Some(p)) {
                bail!("{at}: port {p} is already used by another server");
            }
        }
        servers.push(Server {
            name: s.name.clone(),
            base,
            effective,
            model,
            gpus: s.gpus.clone(),
            tp,
            port: s.port,
        });
    }
    for (i, c) in plan.clients.iter().enumerate() {
        let at = format!("client #{} ({})", i + 1, c.kind());
        if !servers.iter().any(|s| s.name == c.server()) {
            bail!("{at}: server {:?} is not in the plan", c.server());
        }
        match c {
            ClientSpec::Gsm8k {
                min_score,
                num_examples,
                ..
            } => {
                if !(0.0..=1.0).contains(min_score) {
                    bail!("{at}: min_score must be within 0..1");
                }
                if *num_examples == Some(0) {
                    bail!("{at}: num_examples must be positive");
                }
            }
            ClientSpec::FixedSeq {
                isl_osl,
                conc,
                range_ratio,
                repeats,
                off_spec,
                min_output_tok_s,
                ..
            } => {
                if isl_osl.is_empty() || isl_osl.iter().flatten().any(|n| *n == 0) {
                    bail!("{at}: isl_osl must list positive [isl, osl] pairs");
                }
                if conc.is_empty() || conc.contains(&0) {
                    bail!("{at}: conc must list positive concurrencies");
                }
                if !(*range_ratio > 0.0 && *range_ratio <= 1.0) {
                    bail!("{at}: range_ratio must be within (0, 1]");
                }
                if *repeats == 0 {
                    bail!("{at}: repeats must be at least 1");
                }
                if let Some(o) = off_spec {
                    if o.prompts_per_conc == Some(0) {
                        bail!("{at}: off_spec.prompts_per_conc must be positive");
                    }
                    if o.skip_warm.is_some() {
                        bail!("{at}: off_spec.skip_warm is a trace client's (fixed-seq has no warm run of oaka's)");
                    }
                }
                if min_output_tok_s.is_some_and(|m| !m.is_finite() || m <= 0.0) {
                    bail!("{at}: min_output_tok_s must be positive");
                }
            }
            ClientSpec::Trace {
                isl_osl,
                conc,
                range_ratio,
                decode_steps,
                prefill_steps,
                off_spec,
                ..
            } => {
                if let Some(o) = off_spec {
                    if o.prompts_per_conc.is_some() {
                        bail!("{at}: off_spec.prompts_per_conc is a fixed-seq client's; a trace takes skip_warm only");
                    }
                    if o.skip_warm != Some(true) {
                        bail!("{at}: a trace's off_spec must say skip_warm = true (or be left out)");
                    }
                }
                if isl_osl.is_empty() || isl_osl.iter().flatten().any(|n| *n == 0) {
                    bail!("{at}: isl_osl must list positive [isl, osl] pairs");
                }
                if !(2..=1000).contains(decode_steps) {
                    bail!("{at}: decode_steps must be within 2..1000");
                }
                if *prefill_steps > 1000 {
                    bail!("{at}: prefill_steps must be within 0..1000 (0: decode traces only)");
                }
                if conc.is_empty() || conc.contains(&0) {
                    bail!("{at}: conc must list positive concurrencies");
                }
                if !(*range_ratio > 0.0 && *range_ratio <= 1.0) {
                    bail!("{at}: range_ratio must be within (0, 1]");
                }
                let s = servers.iter().find(|s| s.name == c.server()).unwrap();
                if s.effective.pd.is_some() {
                    bail!(
                        "{at}: server {} is prefill and decode servers behind a router; a trace profiles \
                         one SGLang server",
                        s.name
                    );
                }
                if s.effective.engine != Engine::Sglang {
                    bail!(
                        "{at}: server {} runs {}; traces need SGLang's profiler",
                        s.name,
                        s.effective.engine.as_str()
                    );
                }
                for (var, want) in [PROFILER_ENV, TRACE_ADMIN_KEY] {
                    if let Some((_, v)) = s.effective.env.iter().find(|(k, _)| k == var) {
                        if v != want {
                            bail!(
                                "{at}: server {} sets {var}={v}; a trace needs {var}={want}, which oaka sets",
                                s.name
                            );
                        }
                    }
                }
            }
        }
    }
    for s in &servers {
        if plan.traced(&s.name)
            && plan
                .clients
                .iter()
                .any(|c| matches!(c, ClientSpec::FixedSeq { .. }) && c.server() == s.name)
        {
            warnings.push(format!(
                "server {}: its fixed-seq numbers come from a server profiled by a trace client ({}={}); \
                 a trace's own warm run gives its point's number",
                s.name, PROFILER_ENV.0, PROFILER_ENV.1
            ));
        }
    }
    check_lockstep(&plan.clients)?;
    // The arch of the GPUs the plan uses picks per-arch recipes.
    let arch = machine.gpus.as_ref().and_then(|gpus| {
        let mut used: Vec<&String> = servers
            .iter()
            .flat_map(|s| &s.gpus)
            .map(|g| &gpus[*g as usize])
            .collect();
        used.dedup();
        (used.len() == 1).then(|| used[0].clone())
    });
    if let Some(w) = artifacts_warning(dir, sys::artifact_root().as_deref()) {
        warnings.push(w);
    }
    let stacks = stack::load(lib)?;
    let (stack, vary) = check_stack(&plan, &stacks, arch.as_deref(), &mut warnings)?;
    Ok(Checked {
        dir: dir.to_path_buf(),
        plan,
        servers,
        stack,
        arch,
        vary,
        stacks,
        warnings,
        machine: Machine {
            gpus: machine.gpus.clone(),
            rocm: machine.rocm.clone(),
        },
    })
}

/// Validate a lockstep: at least two clients, each on a distinct server, with identical
/// points and repeats so they can start every run together.
fn check_lockstep(clients: &[ClientSpec]) -> Result<()> {
    let points = |c: &ClientSpec| match c {
        ClientSpec::FixedSeq {
            isl_osl, conc, repeats, ..
        } => Some((isl_osl.clone(), conc.clone(), *repeats)),
        ClientSpec::Gsm8k { .. } | ClientSpec::Trace { .. } => None,
    };
    for (i, c) in clients.iter().enumerate() {
        let Some(name) = c.lockstep() else { continue };
        let at = format!("client #{} ({})", i + 1, c.kind());
        if !valid_server_name(name) {
            bail!("{at}: lockstep must match [A-Za-z0-9][A-Za-z0-9_-]*");
        }
        let first = clients.iter().position(|o| o.lockstep() == Some(name)).unwrap();
        if first < i {
            continue;
        }
        let members: Vec<(usize, &ClientSpec)> = clients
            .iter()
            .enumerate()
            .filter(|(_, o)| o.lockstep() == Some(name))
            .collect();
        if members.len() < 2 {
            bail!("{at}: lockstep {name:?} has no other client; give the clients to run together the same name");
        }
        for (j, o) in &members[1..] {
            let at = format!("client #{} ({})", j + 1, o.kind());
            if members.iter().any(|(k, m)| k < j && m.server() == o.server()) {
                bail!(
                    "{at}: lockstep {name:?} has two clients on server {}; each needs its own",
                    o.server()
                );
            }
            if points(o) != points(c) {
                bail!(
                    "{at}: lockstep {name:?} needs the same isl_osl, conc and repeats as client #{}",
                    i + 1
                );
            }
        }
    }
    Ok(())
}

/// A Work Directory belongs in a numbered task dir under the worker's artifact root, so
/// that its scripts and results are kept with the task.
fn artifacts_warning(dir: &Path, root: Option<&Path>) -> Option<String> {
    let root = root?;
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if dir == root {
        Some(format!(
            "the Work Directory is the artifact root {} itself; work in a numbered task dir under it",
            root.display()
        ))
    } else if !dir.starts_with(&root) {
        Some(format!(
            "the Work Directory is outside the artifact root {} (AKAO_ARTIFACT_ROOT); its results will not \
             be kept with this worker's tasks",
            root.display()
        ))
    } else {
        None
    }
}

/// Check profile `arch` targets against this container.  Each server GPU needs a target
/// matching both its arch and the container's ROCm version.  Unknown GPUs constrain only
/// ROCm; unknown ROCm fails any target that specifies a version.
fn check_targets(at: &str, profile: &str, base: &Profile, gpus: &[u32], machine: &Machine) -> Result<()> {
    if base.arch.is_empty() {
        return Ok(());
    }
    let wanted = targets_text(&base.arch);
    let on: Vec<(Option<u32>, Option<&str>)> = match &machine.gpus {
        Some(archs) => gpus
            .iter()
            .map(|g| (Some(*g), Some(archs[*g as usize].as_str())))
            .collect(),
        None => vec![(None, None)],
    };
    for (g, arch) in on {
        let by_arch: Vec<&Target> = base
            .arch
            .iter()
            .filter(|t| arch.is_none_or(|a| t.fits_arch(a)))
            .collect();
        if by_arch.is_empty() {
            bail!(
                "{at}: GPU {} is {}, but profile {profile} is for {wanted}",
                g.unwrap(),
                arch.unwrap()
            );
        }
        let fits: Vec<Option<bool>> = by_arch.iter().map(|t| t.fits_rocm(machine.rocm.as_deref())).collect();
        if fits.contains(&Some(true)) {
            continue;
        }
        match &machine.rocm {
            None => bail!(
                "{at}: profile {profile} is for {wanted}, and this container's ROCm version is unknown \
                 (no .info/version under $ROCM_PATH, $ROCM_HOME or /opt/rocm; set OAKA_ROCM)"
            ),
            Some(v) => bail!(
                "{at}: this container has ROCm {v}{}, but profile {profile} is for {wanted}; \
                 pick a profile for it (oaka profile ls) or a matching container",
                arch.map(|a| format!(" on {a}")).unwrap_or_default()
            ),
        }
    }
    Ok(())
}

/// A revision as git takes it; quoted where it is used, but never an option.
fn valid_rev(r: &str) -> bool {
    !r.is_empty() && !r.starts_with('-') && !r.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn check_stack(
    plan: &Plan,
    stacks: &Stacks,
    arch: Option<&str>,
    warnings: &mut Vec<String>,
) -> Result<(Vec<StackPkg>, Vary)> {
    for name in plan.stack.keys() {
        if stacks.get(name).is_none() {
            bail!(
                "[stack.{name}]: no package {name} in {}; it has: {}",
                stacks.path.display(),
                if stacks.packages.is_empty() {
                    "<none>".to_string()
                } else {
                    stacks.names().join(" ")
                }
            );
        }
    }
    let mut pkgs = Vec::new();
    let mut vary = Vary::No;
    for (name, pkg) in &stacks.packages {
        let Some(s) = plan.stack.get(name) else {
            continue;
        };
        let at = format!("[stack.{name}]");
        let install = pkg
            .recipe(arch)
            .with_context(|| format!("{at}: {name} in {}", stacks.path.display()))?;
        if !s.tree.starts_with('/') || s.tree.contains(['\n', '\t']) {
            bail!("{at}: tree must be an absolute path, e.g. $AKAO_ARTIFACT_ROOT/repos/{name}");
        }
        let tree = s.tree.trim_end_matches('/').to_string();
        if tree == pkg.repo.trim_end_matches('/') {
            bail!(
                "{at}: tree is the package's repo {}; use a worktree of it \
                 (oaka creates one when the tree does not exist)",
                pkg.repo
            );
        }
        let given = [s.commit.is_some(), s.commits.is_some(), s.bisect.is_some()];
        if given.iter().filter(|g| **g).count() > 1 {
            bail!("{at}: set one of commit, commits, bisect");
        }
        let mut revs: Vec<&String> = s.commit.iter().collect();
        let mut default_clean = CleanWhen::Never;
        if let Some(commits) = &s.commits {
            if commits.len() < 2 {
                bail!("{at}: commits needs at least two revisions, e.g. [\"<A>\", \"<B>\", \"<A>\"]; one is `commit`");
            }
            revs.extend(commits);
        }
        if let Some(b) = &s.bisect {
            if b.good == b.bad {
                bail!("{at}: bisect.good and bisect.bad are the same revision");
            }
            revs.extend([&b.good, &b.bad]);
            default_clean = CleanWhen::BeforeInstall;
        }
        if revs.iter().any(|r| r.is_empty()) {
            bail!("{at}: a revision is empty; fill it in, or remove commit to install the tree as it is");
        }
        if let Some(r) = revs.iter().find(|r| !valid_rev(r)) {
            bail!("{at}: {r:?} is not a git revision");
        }
        let exists = Path::new(&tree).exists();
        if !exists && revs.is_empty() {
            bail!(
                "{at}: tree {tree} does not exist; set commit to create it as a worktree of {}",
                pkg.repo
            );
        }
        if !exists && !Path::new(&pkg.repo).is_dir() {
            warnings.push(format!(
                "{at}: neither the tree {tree} nor the repo {} exists on this machine",
                pkg.repo
            ));
        }
        let varying = s.commits.is_some() || s.bisect.is_some();
        if varying && vary != Vary::No {
            bail!("{at}: only one package may vary (commits or bisect) in a plan");
        }
        if let Some(commits) = &s.commits {
            vary = Vary::Commits {
                package: name.clone(),
                commits: commits.clone(),
            };
        }
        if let Some(b) = &s.bisect {
            vary = Vary::Bisect {
                package: name.clone(),
                good: b.good.clone(),
                bad: b.bad.clone(),
            };
        }
        pkgs.push(StackPkg {
            name: name.clone(),
            tree,
            install: install.to_string(),
            commit: if varying { None } else { s.commit.clone() },
            clean: s.clean.unwrap_or(default_clean),
        });
    }
    if vary != Vary::No && plan.clients.is_empty() {
        bail!("[stack]: a plan that varies the stack needs at least one [[client]] to measure with");
    }
    if let Vary::Bisect { package, .. } = &vary {
        let mut gated = false;
        for c in &plan.clients {
            match c {
                ClientSpec::Gsm8k { .. } => gated = true,
                ClientSpec::FixedSeq {
                    min_output_tok_s,
                    isl_osl,
                    conc,
                    ..
                } => {
                    gated |= min_output_tok_s.is_some();
                    if isl_osl.len() * conc.len() > 1 {
                        warnings.push(format!(
                            "[stack.{package}]: bisect measures every point of every client at each step; \
                             one cheap, high-contrast point is usually enough"
                        ));
                    }
                }
                ClientSpec::Trace { .. } => warnings.push(format!(
                    "[stack.{package}]: bisect traces at every step; a trace is no gate and costs minutes"
                )),
            }
        }
        if !gated {
            bail!(
                "[stack.{package}]: bisect needs a gate to decide good/bad: a gsm8k client (min_score) \
                 or a fixed-seq client with min_output_tok_s"
            );
        }
    }
    Ok((pkgs, vary))
}

/// Values compile chose automatically; kept so a recompile does not move them.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Lock {
    #[serde(default)]
    pub port: BTreeMap<String, u16>,
}

pub fn load_lock(dir: &Path) -> Result<Lock> {
    let path = dir.join(LOCK);
    if !path.exists() {
        return Ok(Lock::default());
    }
    let text = fs::read_to_string(&path)?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn save_lock(dir: &Path, lock: &Lock) -> Result<()> {
    let text = format!(
        "# Written by `oaka compile`: values it chose for the plan.  Delete to choose again.\n{}",
        toml::to_string(lock)?
    );
    fs::write(dir.join(LOCK), text).context("writing plan.lock.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> (Library, PathBuf) {
        let dir = std::env::temp_dir().join(format!("oaka-plan-{}-{}", std::process::id(), fastrand::u32(..)));
        let lib = Library { root: dir.clone() };
        fs::create_dir_all(lib.profiles_dir().join("m")).unwrap();
        fs::write(
            lib.profile_path("m/base"),
            "model = '/model/m'\narch = ['gfx950']\n[args]\npage-size = 1\n",
        )
        .unwrap();
        fs::write(lib.profile_path("m/tp2"), "extends = 'm/base'\ntp = 2\n").unwrap();
        fs::write(
            lib.profile_path("m/new"),
            "extends = 'm/base'\narch = [['gfx950', '10.1']]\n",
        )
        .unwrap();
        (lib, dir)
    }

    fn checked(lib: &Library, text: &str, machine: Machine) -> Result<Checked> {
        check_plan(Path::new("/w"), toml::from_str(text)?, lib, &machine)
    }

    fn eight(arch: &str) -> Machine {
        Machine {
            gpus: Some(vec![arch.to_string(); 8]),
            rocm: None,
        }
    }

    fn rocm(v: &str) -> Machine {
        Machine {
            gpus: None,
            rocm: Some(v.to_string()),
        }
    }

    const OK: &str = r#"
[[server]]
name = "a"
profile = "m/base"
gpus = [3]
[server.args]
page-size = 64
[[client]]
kind = "fixed-seq"
server = "a"
isl_osl = [[1024, 1024]]
conc = [4, 8]
[[client]]
kind = "gsm8k"
server = "a"
"#;

    #[test]
    fn valid_plan() {
        let (lib, dir) = lib();
        let c = checked(&lib, OK, eight("gfx950")).unwrap();
        let s = &c.servers[0];
        assert_eq!(s.tp, 1);
        assert_eq!(s.effective.launch_args(), vec![vec!["--page-size", "64"]]);
        assert_eq!(s.base.launch_args(), vec![vec!["--page-size", "1"]]);
        assert_eq!(s.served_name(), "/model/m");
        match &c.plan.clients[0] {
            ClientSpec::FixedSeq {
                range_ratio, repeats, ..
            } => assert_eq!((*range_ratio, *repeats), (0.8, 1)),
            _ => panic!(),
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pd_servers_share_out_the_gpus() {
        let (lib, dir) = lib();
        fs::write(
            lib.profile_path("m/pd"),
            "extends = 'm/tp2'\narch = ['gfx950']\n[pd.decode]\ncount = 2\n",
        )
        .unwrap();
        fs::write(lib.profile_path("m/pd-any"), "extends = 'm/base'\n[pd]\n").unwrap();
        let plan =
            |profile: &str, gpus: &str| format!("[[server]]\nname = 'pd'\nprofile = '{profile}'\ngpus = {gpus}\n");
        let c = checked(&lib, &plan("m/pd", "[2, 3, 4, 5, 6, 7]"), eight("gfx950")).unwrap();
        let s = &c.servers[0];
        assert_eq!(s.tp, 2);
        let names: Vec<(String, Role, Vec<u32>)> = s.pd_servers();
        assert_eq!(
            names,
            [
                ("pd.prefill0".to_string(), Role::Prefill, vec![2, 3]),
                ("pd.decode0".to_string(), Role::Decode, vec![4, 5]),
                ("pd.decode1".to_string(), Role::Decode, vec![6, 7]),
            ]
        );
        assert_eq!(
            s.port_slots(),
            ["pd", "pd.prefill0", "pd.prefill0.bootstrap", "pd.decode0", "pd.decode1"]
        );
        // No tp pin: an equal share each.  An empty [pd] is one prefill and one decode server.
        let c = checked(&lib, &plan("m/pd-any", "[0, 1, 2, 3]"), Machine::default()).unwrap();
        assert_eq!((c.servers[0].tp, c.servers[0].pd_servers().len()), (2, 2));

        let bad = |text: &str, needle: &str| {
            let e = format!("{:#}", checked(&lib, text, Machine::default()).err().expect(needle));
            assert!(e.contains(needle), "{e:?} lacks {needle:?}");
        };
        bad(
            &plan("m/pd", "[0, 1, 2, 3]"),
            "runs 1 prefill + 2 decode servers of tp = 2, which need 6 GPUs, but gpus lists 4",
        );
        bad(
            &plan("m/pd-any", "[0, 1, 2]"),
            "each on an equal share of gpus, but gpus lists 3",
        );
        bad(
            &format!(
                "{}[[client]]\nkind = 'trace'\nserver = 'pd'\nisl_osl = [[1024, 1024]]\nconc = [16]\n",
                plan("m/pd-any", "[0, 1]")
            ),
            "server pd is prefill and decode servers behind a router; a trace profiles one SGLang server",
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects() {
        let (lib, dir) = lib();
        let bad = |text: &str, machine, needle: &str| {
            let e = format!("{:#}", checked(&lib, text, machine).err().expect(needle));
            assert!(e.contains(needle), "{e:?} lacks {needle:?}");
        };
        bad(OK, eight("gfx1250"), "is for gfx950");
        bad(&OK.replace("[3]", "[9]"), eight("gfx950"), "does not exist");
        bad(&OK.replace("[3]", "[]"), Machine::default(), "gpus is empty");
        bad(&OK.replace("m/base", "m/tp2"), Machine::default(), "pins tp = 2");
        bad(
            &OK.replace("page-size = 64", "port = 1"),
            Machine::default(),
            "set by oaka",
        );
        bad(
            &OK.replace("server = \"a\"", "server = \"b\""),
            Machine::default(),
            "not in the plan",
        );
        bad(
            &OK.replace("conc = [4, 8]", "conc = [4, 8]\nwarmups = 3"),
            Machine::default(),
            "unknown field",
        );
        bad(
            &OK.replace("conc = [4, 8]", "conc = []"),
            Machine::default(),
            "positive concurrencies",
        );
        bad(
            &format!("{OK}\n[[server]]\nname = 'b'\nprofile = 'm/base'\ngpus = [3]\n"),
            Machine::default(),
            "already used by server a",
        );
        bad(
            &OK.replace("m/base", ""),
            Machine::default(),
            "pick one of: m/base m/new m/tp2",
        );
        // lockstep: two or more fixed-seq clients, one per server, the same points.
        let pair = |a: &str, b: &str| {
            format!(
                "{OK}[[server]]\nname = 'b'\nprofile = 'm/base'\ngpus = [4]\n\
                 [[client]]\nkind = 'fixed-seq'\nserver = 'a'\nisl_osl = [[1024, 1024]]\nconc = [4, 8]\n{a}\n\
                 [[client]]\nkind = 'fixed-seq'\nserver = 'b'\nisl_osl = [[1024, 1024]]\nconc = [4, 8]\n{b}\n"
            )
        };
        let both = "lockstep = 'ab'";
        assert!(checked(&lib, &pair(both, both), Machine::default()).is_ok());
        bad(
            &pair(both, ""),
            Machine::default(),
            "lockstep \"ab\" has no other client",
        );
        bad(
            &pair(both, &format!("{both}\nrepeats = 3")),
            Machine::default(),
            "client #4 (fixed-seq): lockstep \"ab\" needs the same isl_osl, conc and repeats as client #3",
        );
        bad(
            &pair(both, both).replace("server = 'b'", "server = 'a'"),
            Machine::default(),
            "has two clients on server a",
        );
        bad(&pair("lockstep = 'a b'", ""), Machine::default(), "lockstep must match");
        bad(
            &OK.replace("kind = \"gsm8k\"", "kind = \"gsm8k\"\nlockstep = 'ab'"),
            Machine::default(),
            "unknown field",
        );
        // trace: points like fixed-seq's, an SGLang server whose profiler env oaka sets.
        let trace = |extra: &str| {
            format!("{OK}[[client]]\nkind = 'trace'\nserver = 'a'\nisl_osl = [[1024, 1024]]\nconc = [16]\n{extra}\n")
        };
        let c = checked(&lib, &trace(""), Machine::default()).unwrap();
        assert!(c.plan.traced("a"));
        assert!(
            c.warnings
                .iter()
                .any(|w| w.contains("fixed-seq numbers come from a server profiled")),
            "{:?}",
            c.warnings
        );
        bad(&trace("repeats = 2"), Machine::default(), "unknown field");
        // off_spec: a trace takes skip_warm = true only; fixed-seq never takes it.
        checked(&lib, &trace("off_spec = { skip_warm = true }"), Machine::default()).unwrap();
        bad(
            &trace("off_spec = { skip_warm = false }"),
            Machine::default(),
            "must say skip_warm = true",
        );
        bad(
            &trace("off_spec = { prompts_per_conc = 4, skip_warm = true }"),
            Machine::default(),
            "a fixed-seq client's",
        );
        bad(
            &trace("off_spec = { warm = false }"),
            Machine::default(),
            "unknown field",
        );
        bad(
            &OK.replace("conc = [4, 8]", "conc = [4, 8]\noff_spec = { skip_warm = true }"),
            Machine::default(),
            "a trace client's",
        );
        bad(
            &trace("decode_steps = 1"),
            Machine::default(),
            "decode_steps must be within 2..1000",
        );
        let c = checked(&lib, &trace("decode_steps = 20"), Machine::default()).unwrap();
        assert!(matches!(
            c.plan.clients.last(),
            Some(ClientSpec::Trace {
                decode_steps: 20,
                prefill_steps: 10,
                ..
            })
        ));
        bad(
            &trace("prefill_steps = 1001"),
            Machine::default(),
            "prefill_steps must be within 0..1000",
        );
        let c = checked(&lib, &trace("prefill_steps = 0"), Machine::default()).unwrap();
        assert!(matches!(
            c.plan.clients.last(),
            Some(ClientSpec::Trace { prefill_steps: 0, .. })
        ));
        bad(
            &trace("").replace("conc = [16]", "conc = [0]"),
            Machine::default(),
            "positive concurrencies",
        );
        bad(
            &trace("").replace(
                "page-size = 64",
                "page-size = 64\n[server.env]\nSGLANG_PROFILE_V2 = '0'",
            ),
            Machine::default(),
            "client #3 (trace): server a sets SGLANG_PROFILE_V2=0; a trace needs SGLANG_PROFILE_V2=1, which oaka sets",
        );
        bad(
            &trace("").replace(
                "page-size = 64",
                "page-size = 64\n[server.env]\nSGLANG_ADMIN_API_KEY = 'mine'",
            ),
            Machine::default(),
            "server a sets SGLANG_ADMIN_API_KEY=mine; a trace needs SGLANG_ADMIN_API_KEY=oaka-trace-local, which oaka sets",
        );
        fs::write(lib.profile_path("m/vllm"), "extends = 'm/base'\nengine = 'vllm'\n").unwrap();
        bad(
            &trace("").replace("m/base", "m/vllm"),
            Machine::default(),
            "server a runs vllm; traces need SGLang's profiler",
        );
        fs::remove_file(lib.profile_path("m/vllm")).unwrap();
        // ROCm: a profile for another version, or a container whose version is unknown.
        let new = OK.replace("m/base", "m/new");
        bad(
            &new,
            rocm("10.0.0"),
            "this container has ROCm 10.0.0, but profile m/new is for gfx950:10.1",
        );
        let mut both = eight("gfx950");
        both.rocm = Some("10.0.1".into());
        bad(
            &new,
            both,
            "this container has ROCm 10.0.1 on gfx950, but profile m/new is for gfx950:10.1",
        );
        bad(&new, Machine::default(), "this container's ROCm version is unknown");
        assert!(checked(&lib, &new, rocm("10.1.2")).is_ok());
        let mut fits = eight("gfx950");
        fits.rocm = Some("10.1.0".into());
        assert!(checked(&lib, &new, fits).is_ok());
        assert!(checked(&lib, OK, rocm("10.0.0")).is_ok(), "no rocm in the profile: any");
        fs::remove_dir_all(dir).unwrap();
    }
}
