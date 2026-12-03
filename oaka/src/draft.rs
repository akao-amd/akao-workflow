//! `oaka draft`: write an initial plan.toml.
//!
//! Combine caller hints (often from an agent with more context) with machine probes.
//! The result is a starting point, not a validated plan: comments list unresolved choices,
//! and `oaka check` names fields that still need values.

use crate::plan::{valid_server_name, PLAN};
use crate::profile::{Engine, Library};
use crate::stack;
use crate::sys;
use anyhow::{bail, Result};
use std::fs;
use std::path::Path;

pub struct Options {
    /// The work directory the plan is drafted for (its task dir names the stack trees' purpose).
    pub dir: std::path::PathBuf,
    pub profiles: Vec<String>,
    pub gpus: Vec<u32>,
    pub clients: Vec<String>,
    /// Packages from stacks.toml for which to add [stack.<name>] blocks.
    pub stacks: Vec<String>,
    /// gsm8k clients with thinking on (reasoning models, e.g. gpt-oss).
    pub thinking: bool,
    pub force: bool,
}

pub const CLIENT_KINDS: &[&str] = &["gsm8k", "fixed-seq", "trace"];

fn server_name(profile: &str, taken: &[String]) -> String {
    let recipe = profile.rsplit('/').next().unwrap_or("main");
    let mut base: String = recipe
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    if !valid_server_name(&base) {
        base = format!("s{base}");
    }
    let mut name = base.clone();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{base}{n}");
        n += 1;
    }
    name
}

pub fn toml_list<T: ToString>(v: &[T]) -> String {
    format!("[{}]", v.iter().map(T::to_string).collect::<Vec<_>>().join(", "))
}

fn client_block(kind: &str, server: &str, thinking: bool, commented: bool) -> String {
    let body = match kind {
        "gsm8k" => format!(
            "[[client]]\nkind = \"gsm8k\"            # accuracy gate: the run stops below min_score\n\
             server = \"{server}\"\nthinking = {thinking}\nmin_score = 0.90\n"
        ),
        "trace" => format!(
            "[[client]]\nkind = \"trace\"            # SGLang GPU traces of these points' steady state (sets SGLANG_PROFILE_V2=1)\n\
             server = \"{server}\"\nisl_osl = [[1024, 1024]]\nconc = [16]\nrange_ratio = 0.8\n"
        ),
        _ => format!(
            "[[client]]\nkind = \"fixed-seq\"        # InferenceX fixed-seq-len throughput\n\
             server = \"{server}\"\nisl_osl = [[1024, 1024], [8192, 1024]]\nconc = [4, 8, 16, 32, 64]\n\
             range_ratio = 0.8\nrepeats = 1                 # the first run is the number; more runs are raw data only\n\
             # min_output_tok_s = 0       # gate: every point's number must reach it (bisect's verdict)\n"
        ),
    };
    if commented {
        body.lines().map(|l| format!("# {l}\n")).collect()
    } else {
        body
    }
}

/// `--stack <package>[@<commit>]`: the package and the revision to fill in, if given.
pub fn stack_arg(s: &str) -> (&str, Option<&str>) {
    match s.split_once('@') {
        Some((p, c)) => (p, Some(c)),
        None => (s, None),
    }
}

/// Drafted `[stack.<name>]` source: `<artifact root>/repos/<name>/<purpose>`.
/// As in CLAUDE.md's "Where you are", `<name>` identifies the package repository and
/// `<purpose>` is the task dir name without its number.  Plans in one task share a tree;
/// other tasks get separate trees.  The worker-specific root prevents collisions between
/// workers' worktrees of the container's checkout.  Without $AKAO_ARTIFACT_ROOT (older
/// containers), use the work dir's parent as the root.
pub fn tree_path(name: &str, dir: &Path) -> String {
    let root = sys::artifact_root().or_else(|| dir.parent().map(Path::to_path_buf));
    format!(
        "{}/repos/{name}/{}",
        root.as_deref().unwrap_or(Path::new("/root")).display(),
        checkout_purpose(dir, root.as_deref())
    )
}

/// Checkout purpose from the work dir's task: `0007_kv_sweep/tp2` under the root -> `kv_sweep`.
/// Fall back to "stack" if the directory provides no usable task description.
pub fn checkout_purpose(dir: &Path, root: Option<&Path>) -> String {
    let task = root
        .and_then(|r| dir.strip_prefix(r).ok())
        .and_then(|rel| rel.components().next())
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .or_else(|| dir.file_name().map(|f| f.to_string_lossy().to_string()))
        .unwrap_or_default();
    let desc = task.trim_start_matches(|c: char| c.is_ascii_digit());
    let desc = if desc.len() < task.len() {
        desc.trim_start_matches('_')
    } else {
        desc
    };
    if desc.is_empty() || desc.contains(|c: char| c.is_whitespace() || c == '/') {
        "stack".to_string()
    } else {
        desc.to_string()
    }
}

pub fn stack_block(name: &str, repo: &str, tree: &str, commit: Option<&str>) -> String {
    [
        format!(
            "[stack.{name}]                # install {name} from a git tree before the servers (library stacks.toml)"
        ),
        format!("# a worktree of {repo}; created at the revision when missing"),
        format!("tree = \"{tree}\""),
        match commit {
            Some(c) => format!("commit = {}", toml::Value::String(c.into())),
            None => {
                "commit = \"\"                   # REQUIRED unless the tree exists; remove to install the tree as it is"
                    .into()
            }
        },
        "# commits = [\"<A>\", \"<B>\", \"<A>\"]          # instead: the whole plan once per revision (A-B-A)".into(),
        "# bisect = { good = \"<A>\", bad = \"<B>\" }   # instead: git bisect; needs a gate (gsm8k, min_output_tok_s)"
            .into(),
        "# clean = \"never\"              # or \"before-install\" (bisect's default): delete its caches first".into(),
    ]
    .iter()
    .map(|l| format!("{l}\n"))
    .collect()
}

pub fn render(lib: &Library, opts: &Options) -> Result<String> {
    for k in &opts.clients {
        if !CLIENT_KINDS.contains(&k.as_str()) {
            bail!("unknown client kind {k:?}; one of {}", CLIENT_KINDS.join(" "));
        }
    }
    let gpus = sys::gpus();
    let arch = sys::arch();
    let rocm = sys::rocm().map(|(v, _)| v);
    let all = lib.list()?;
    let mut fitting = Vec::new();
    for name in &all {
        let p = lib.resolve(name)?;
        if p.fits(arch.as_deref(), rocm.as_deref()) {
            fitting.push(match p.engine {
                Engine::Sglang => name.clone(),
                e => format!("{name} ({e})"),
            });
        }
    }

    let mut out = String::new();
    out += "# oaka plan.  Edit, then: oaka check / oaka compile / oaka run\n";
    match &gpus {
        Some(g) if !g.is_empty() => {
            out += &format!(
                "# this machine: {} GPUs (0-{}), {}, {}\n",
                g.len(),
                g.len() - 1,
                arch.as_deref().unwrap_or("mixed archs"),
                crate::runtime_text(arch.as_deref(), rocm.as_deref())
            )
        }
        _ => out += "# this machine: no GPUs found (no KFD topology, no nvidia-smi)\n",
    }
    out += &format!("# library: {}\n", lib.root.display());
    out += &format!(
        "# profiles{}: {}\n",
        arch.as_ref()
            .map(|a| format!(" for {a}{}", rocm.as_ref().map(|r| format!(":{r}")).unwrap_or_default()))
            .unwrap_or_default(),
        if fitting.is_empty() {
            "<none>".to_string()
        } else {
            fitting.join(" ")
        }
    );
    let models = sys::models();
    if !models.is_empty() {
        out += &format!("# models under /model: {}\n", models.join(" "));
    }

    let profiles = if opts.profiles.is_empty() {
        vec![String::new()]
    } else {
        opts.profiles.clone()
    };
    let stacks = stack::load(lib)?;
    for arg in &opts.stacks {
        let (name, _) = stack_arg(arg);
        if stacks.get(name).is_none() {
            bail!(
                "--stack {name}: not in {}; it has: {}",
                stacks.path.display(),
                stacks.names().join(" ")
            );
        }
    }
    let mut names: Vec<String> = Vec::new();
    let mut free = opts.gpus.clone();
    for profile in &profiles {
        if !profile.is_empty() {
            lib.resolve(profile)?;
        }
        let name = if profile.is_empty() {
            "main".to_string()
        } else {
            server_name(profile, &names)
        };
        // One server takes all supplied GPUs.  Multiple servers take pinned tp or 1 each,
        // in order, multiplied by the number of instances for a PD profile.
        let want = if profiles.len() == 1 {
            free.len()
        } else if profile.is_empty() {
            1
        } else {
            let p = lib.resolve(profile)?;
            (p.tp.unwrap_or(1) * p.instances()) as usize
        };
        let mine: Vec<u32> = if free.len() >= want {
            free.drain(..want).collect()
        } else {
            Vec::new()
        };
        out += "\n[[server]]\n";
        out += &format!("name = \"{name}\"\n");
        out += &format!(
            "profile = \"{profile}\"{}\n",
            if profile.is_empty() {
                "             # REQUIRED: one of the profiles above"
            } else {
                ""
            }
        );
        out += &format!(
            "gpus = {}{}\n",
            toml_list(&mine),
            if mine.is_empty() {
                "                   # REQUIRED: GPU indices; --tp = their count"
            } else {
                ""
            }
        );
        out += "# port = 29911            # default: a free port in 29900-30100, kept in plan.lock.toml\n";
        out += "# model = \"/model/...\"    # default: the profile's model\n";
        out += "[server.env]               # overrides on top of the profile; NAME = false unsets\n";
        out += "[server.args]              # server flags without --; true = bare flag, false = drop\n";
        names.push(name);
    }

    for arg in &opts.stacks {
        let (name, commit) = stack_arg(arg);
        let repo = &stacks.get(name).unwrap().repo;
        out += "\n";
        out += &stack_block(name, repo, &tree_path(name, &opts.dir), commit);
    }

    out += "\n";
    if opts.clients.is_empty() {
        out += "# clients run in this order once every server is ready; uncomment what you need.\n";
        for kind in CLIENT_KINDS {
            out += "\n";
            out += &client_block(kind, &names[0], opts.thinking, true);
        }
    } else {
        for kind in &opts.clients {
            for name in &names {
                out += "\n";
                out += &client_block(kind, name, opts.thinking, false);
            }
        }
    }
    Ok(out)
}

pub fn run(dir: &Path, lib: &Library, opts: &Options) -> Result<()> {
    let path = dir.join(PLAN);
    if path.exists() && !opts.force {
        bail!("{} exists; use --force to overwrite it", path.display());
    }
    let text = render(lib, opts)?;
    fs::write(&path, &text)?;
    print!("{text}");
    eprintln!("oaka: wrote {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan;

    #[test]
    fn drafts_parse_and_hinted_ones_check() {
        let root = std::env::temp_dir().join(format!("oaka-draft-{}-{}", std::process::id(), fastrand::u32(..)));
        let lib = Library { root: root.clone() };
        fs::create_dir_all(lib.profiles_dir().join("m")).unwrap();
        fs::write(lib.profile_path("m/triton"), "model = '/model/m'\n").unwrap();
        fs::write(lib.profile_path("m/tp2"), "model = '/model/m'\ntp = 2\n").unwrap();

        let bare = render(
            &lib,
            &Options {
                dir: root.clone(),
                profiles: vec![],
                gpus: vec![],
                clients: vec![],
                stacks: vec![],
                thinking: false,
                force: false,
            },
        )
        .unwrap();
        let p: plan::Plan = toml::from_str(&bare).unwrap();
        assert!(p.clients.is_empty());
        let e = plan::check_plan(&root, p, &lib, &plan::Machine::default())
            .err()
            .unwrap();
        assert!(format!("{e:#}").contains("profile is empty"));

        let opts = Options {
            dir: root.clone(),
            profiles: vec!["m/triton".into(), "m/tp2".into()],
            gpus: vec![5, 6, 7],
            clients: vec!["gsm8k".into(), "fixed-seq".into()],
            stacks: vec![],
            thinking: false,
            force: false,
        };
        let text = render(&lib, &opts).unwrap();
        let checked = plan::check_plan(&root, toml::from_str(&text).unwrap(), &lib, &plan::Machine::default()).unwrap();
        assert_eq!(checked.servers[0].gpus, [5]);
        assert_eq!(checked.servers[1].gpus, [6, 7]);
        assert_eq!(checked.servers[1].name, "tp2");
        assert_eq!(checked.plan.clients.len(), 4);
        let text = render(
            &lib,
            &Options {
                clients: vec!["trace".into()],
                ..opts
            },
        )
        .unwrap();
        let checked = plan::check_plan(&root, toml::from_str(&text).unwrap(), &lib, &plan::Machine::default()).unwrap();
        assert!(checked.plan.traced("triton") && checked.plan.traced("tp2"));

        // --stack: use this task's package checkout under the worker's repos/.
        fs::write(
            lib.root.join("stacks.toml"),
            "[sglang]\nrepo = '/sgl-workspace/sglang'\nmodule = 'sglang'\ninstall = 'true'\n",
        )
        .unwrap();
        let text = render(
            &lib,
            &Options {
                dir: root.join("0007_kv_sweep"),
                profiles: vec!["m/triton".into()],
                gpus: vec![5],
                clients: vec![],
                stacks: vec!["sglang@abc123".into()],
                thinking: false,
                force: false,
            },
        )
        .unwrap();
        let p: plan::Plan = toml::from_str(&text).unwrap();
        let tree = &p.stack["sglang"].tree;
        assert!(
            tree.starts_with('/') && tree.ends_with("/repos/sglang/kv_sweep"),
            "{tree}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_checkouts_purpose_is_its_tasks_name() {
        let root = Path::new("/2026/ww44/w");
        let p = |d: &str| checkout_purpose(&root.join(d), Some(root));
        assert_eq!(p("0007_kv_sweep"), "kv_sweep");
        assert_eq!(p("0007_kv_sweep/tp1x2"), "kv_sweep");
        assert_eq!(p("scratch"), "scratch");
        assert_eq!(p("0012"), "stack");
        assert_eq!(
            checkout_purpose(Path::new("/elsewhere/0003_bisect"), Some(root)),
            "bisect"
        );
    }
}
