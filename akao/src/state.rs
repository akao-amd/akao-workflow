//! Persistent state under the config root (`config_root`: `$AKAO_CONFIG_ROOT`, else the
//! console checkout's git-ignored `.state/`):
//!
//! ```text
//! <config root>/
//!   config.toml       key = "value" settings (see KEYS)
//!   hosts.tsv         one row per remote box (see Host)
//!   .ssh/             ssh config (-F) and the keys it names
//!   container_home/   template copied to <host_home>/container_home/akao_<name>
//! ```
//!
//! The work year and week are derived from today's ISO year/week, not stored.

use anyhow::{bail, Context, Result};
use chrono::Datelike;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_DOCKER_SOCK: &str = "/var/run/docker.sock";

/// Known config keys: (name, default, description). `{year}` expands to the work year.
pub const KEYS: &[(&str, Option<&str>, &str)] = &[
    (
        "deploy_src",
        Some("/{year}"),
        "local directory holding the control plane",
    ),
    (
        "deploy_paths",
        Some(""),
        "extra space-separated paths under deploy_src shipped to <host_home>/<year>; none by \
         default: skills, utils, oaka and CLAUDE.md come from the repo, $AKAO_REPO_ROOT",
    ),
    (
        "infx_repo",
        Some("https://github.com/SemiAnalysisAI/InferenceX.git"),
        "InferenceX repository for /<year>/nocopy/InferenceX; init normally refreshes main, \
         while --keep-infx preserves an existing checkout (oaka's benchmark client)",
    ),
    (
        "infx_local",
        Some("/{year}/nocopy/InferenceX"),
        "this machine's InferenceX clone, which `akao mirror` reads its configs from",
    ),
    (
        "infx_dashboard",
        Some("https://inferencex.semianalysis.com"),
        "the InferenceX dashboard, whose public API `akao mirror --dashboard` reads",
    ),
    (
        "infx_snapshot",
        Some("https://codeload.github.com/SemiAnalysisAI/InferenceX/tar.gz/{sha}"),
        "a tarball of InferenceX at commit {sha}: the tree a dashboard run ran at",
    ),
];

pub struct State {
    pub root: PathBuf,
    /// Where `root` came from (`config_root`).
    pub from: &'static str,
    config: BTreeMap<String, String>,
}

impl State {
    pub fn load() -> Result<State> {
        let (root, from) = config_root()?;
        if !root.is_dir() {
            if from == CONFIG_ROOT_ENV {
                bail!("{CONFIG_ROOT_ENV}={} is not a directory", root.display());
            }
            bail!(
                "{} is not a directory: put the state there (config.toml, hosts.tsv, .ssh/, \
                 container_home/) or export {CONFIG_ROOT_ENV}=<state dir>",
                root.display()
            );
        }
        let path = root.join("config.toml");
        let config = if path.exists() {
            let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?
        } else {
            BTreeMap::new()
        };
        Ok(State { root, from, config })
    }

    pub fn hosts_path(&self) -> PathBuf {
        self.root.join("hosts.tsv")
    }

    pub fn home_template(&self) -> PathBuf {
        self.root.join("container_home")
    }

    /// Effective value of a known key: explicit setting or default, with `{year}` expanded.
    pub fn get(&self, key: &str) -> Result<Option<String>> {
        let (_, default, _) = KEYS
            .iter()
            .find(|(k, _, _)| *k == key)
            .with_context(|| format!("unknown config key '{key}' (see `akao config ls`)"))?;
        let v = self.config.get(key).map(String::as_str).or(*default);
        Ok(v.map(|v| v.replace("{year}", &work_year())))
    }

    pub fn require(&self, key: &str) -> Result<String> {
        self.get(key)?
            .with_context(|| format!("config key '{key}' is not set; run `akao config set {key} <value>`"))
    }

    pub fn is_explicit(&self, key: &str) -> bool {
        self.config.contains_key(key)
    }

    pub fn set(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        self.get(key)?; // validates the key
        match value {
            Some(v) => self.config.insert(key.to_string(), v.to_string()),
            None => self.config.remove(key),
        };
        let path = self.root.join("config.toml");
        fs::write(&path, toml::to_string(&self.config)?).with_context(|| format!("writing {}", path.display()))
    }

    pub fn load_hosts(&self) -> Result<Vec<Host>> {
        let path = self.hosts_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        parse_hosts(&text).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn save_hosts(&self, hosts: &[Host]) -> Result<()> {
        write_atomic(&self.hosts_path(), &format_hosts(hosts))
    }

    pub fn host(&self, nick: &str) -> Result<Host> {
        self.load_hosts()?
            .into_iter()
            .find(|h| h.nick == nick)
            .with_context(|| {
                format!(
                    "host '{nick}' is not in {}; add it with `akao host add {nick} --home <dir> --model <dir>`",
                    self.hosts_path().display()
                )
            })
    }
}

fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("renaming to {}", path.display()))
}

/// ISO year of today, e.g. "2026".
pub fn work_year() -> String {
    chrono::Local::now().iso_week().year().to_string()
}

/// ISO week of today, e.g. "ww41".
pub fn work_week() -> String {
    format!("ww{:02}", chrono::Local::now().iso_week().week())
}

/// Repo checkout used by an agent: CLAUDE.md, skills and tool sources.
/// On the console, `akao init` ships this checkout; in a worker, it is the worker's
/// own clone at [`WORKER_REPO`].
pub const REPO_ROOT_ENV: &str = "AKAO_REPO_ROOT";

/// Where `akao init` puts a worker's clone of the repo: its home, a bind mount.
pub const WORKER_REPO: &str = "/root/akao-workflow";

/// The console's checkout of this repo: `$AKAO_REPO_ROOT`, else /root/akao-workflow.
pub fn repo_root() -> Result<(String, &'static str)> {
    match std::env::var(REPO_ROOT_ENV) {
        Ok(r) if !r.is_empty() => {
            if !r.starts_with('/') {
                bail!("{REPO_ROOT_ENV}={r} must be an absolute path");
            }
            Ok((r.trim_end_matches('/').to_string(), REPO_ROOT_ENV))
        }
        _ => Ok((WORKER_REPO.to_string(), "default")),
    }
}

/// Names the directory holding akao's state (config.toml, hosts.tsv, .ssh/, container_home/).
pub const CONFIG_ROOT_ENV: &str = "AKAO_CONFIG_ROOT";

/// The config root's default inside the console's checkout (git-ignored); utils/ssh falls
/// back to the same path.
pub const STATE_DIR: &str = ".state";

/// The config root and where it came from: `$AKAO_CONFIG_ROOT`, else `<repo root>/.state`.
pub fn config_root() -> Result<(PathBuf, &'static str)> {
    match std::env::var_os(CONFIG_ROOT_ENV) {
        Some(r) if !r.is_empty() => Ok((PathBuf::from(r), CONFIG_ROOT_ENV)),
        _ => Ok((Path::new(&repo_root()?.0).join(STATE_DIR), "default")),
    }
}

/// Validate the checkout init ships: a git work tree with CLAUDE.md and
/// the static oaka built by the post-commit hook in oaka/bin.
pub fn shippable_repo() -> Result<String> {
    let (root, from) = repo_root()?;
    let claude_md = Path::new(&root).join("CLAUDE.md");
    if !Path::new(&root).join(".git").exists() || !claude_md.is_file() {
        bail!(
            "{root} ({from}) is not a checkout of akao-workflow with CLAUDE.md; \
             export {REPO_ROOT_ENV}=<your checkout>"
        );
    }
    if !Path::new(&root).join("oaka/bin/oaka").is_file() {
        bail!("no {root}/oaka/bin/oaka: commit in akao-workflow (the post-commit hook builds it)");
    }
    Ok(root)
}

/// Agent artifact root: the directory holding its numbered dirs.  `akao init`
/// pins the worker's root into its container; on the console, this is the controller's root.
pub const ARTIFACT_ROOT_ENV: &str = "AKAO_ARTIFACT_ROOT";

/// User-assigned controller name: gives it its own record at
/// `/<year>/<week>/controller/<name>` instead of the week's shared record.
pub const CONTROLLER_ENV: &str = "AKAO_CONTROLLER";

/// The console agent's artifact root and where it came from: `$AKAO_ARTIFACT_ROOT` when
/// set (then the year and week play no part), else `/<year>/<week>/controller/<name>` for a
/// named controller (`$AKAO_CONTROLLER`), else the shared `/<year>/<week>/controller`.
pub fn artifact_root() -> Result<(String, &'static str)> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    controller_root(
        var(ARTIFACT_ROOT_ENV).as_deref(),
        var(CONTROLLER_ENV).as_deref(),
        &work_year(),
        &work_week(),
    )
}

/// `artifact_root` without the environment, for tests.
pub fn controller_root(
    explicit: Option<&str>,
    name: Option<&str>,
    year: &str,
    week: &str,
) -> Result<(String, &'static str)> {
    if let Some(r) = explicit {
        if !r.starts_with('/') {
            bail!("{ARTIFACT_ROOT_ENV}={r} must be an absolute path");
        }
        return Ok((r.trim_end_matches('/').to_string(), ARTIFACT_ROOT_ENV));
    }
    let shared = format!("/{year}/{week}/controller");
    match name {
        Some(n) => {
            check_controller_name(n)?;
            Ok((format!("{shared}/{n}"), CONTROLLER_ENV))
        }
        None => Ok((shared, "derived")),
    }
}

/// A controller name is one plain path component of at most 64 characters: letters,
/// digits, `.`, `_`, `-`; no leading `.` or `-`, and not all digits (a three-digit name
/// would be read as a record number in the shared root).  `repos`, `bin` and `misc` are
/// reserved: the journal excludes those directories, so a record there would not be kept.
pub fn check_controller_name(n: &str) -> Result<()> {
    if matches!(n, "repos" | "bin" | "misc") {
        bail!("{CONTROLLER_ENV}={n} is reserved: the journal excludes repos/, bin/ and misc/; choose another name");
    }
    let plain = !n.is_empty()
        && n.len() <= 64
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !n.starts_with(['.', '-'])
        && !n.chars().all(|c| c.is_ascii_digit());
    if !plain {
        bail!(
            "{CONTROLLER_ENV}={n} is not a controller name: use letters, digits, '.', '_' or '-' (not leading '.' \
             or '-', not all digits, at most 64)"
        );
    }
    Ok(())
}

/// One row of hosts.tsv. Optional columns are written as `-`.
#[derive(Debug, Clone, PartialEq)]
pub struct Host {
    /// ssh Host alias, resolved through ~/.ssh/config.
    pub nick: String,
    /// Model directory on the host, mounted as /model.
    pub model_path: String,
    /// Docker socket on the host; None means /var/run/docker.sock.
    pub docker_sock: Option<String>,
    /// The root of everything we create on the host (holds <year>/ and container_home/).
    pub host_home: String,
    /// Extra `docker run` arguments appended after the skeleton, shell-quoted.
    pub rest: Option<String>,
}

pub const HOSTS_HEADER: &str = "# nick\tmodel_path\tdocker_sock\thost_home\trest";

impl Host {
    /// host_home without a trailing slash ("" for "/"), to join paths onto.
    pub fn home(&self) -> &str {
        self.host_home.trim_end_matches('/')
    }

    pub fn docker_sock(&self) -> &str {
        self.docker_sock.as_deref().unwrap_or(DEFAULT_DOCKER_SOCK)
    }

    pub fn rest_args(&self) -> Result<Vec<String>> {
        match &self.rest {
            None => Ok(Vec::new()),
            Some(r) => shlex::split(r).with_context(|| format!("host '{}': cannot parse rest args: {r}", self.nick)),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !valid_name(&self.nick) {
            bail!("invalid host nick '{}'", self.nick);
        }
        for (what, v) in [("model_path", &self.model_path), ("host_home", &self.host_home)] {
            if !v.starts_with('/') {
                bail!("host '{}': {what} must be an absolute path: {v}", self.nick);
            }
            // Docker reports mount sources normalized; ours must compare equal to them.
            if v.trim_end_matches('/')
                .split('/')
                .skip(1)
                .any(|c| matches!(c, "" | "." | ".."))
            {
                bail!(
                    "host '{}': {what} must be a plain path (no //, . or ..): {v}",
                    self.nick
                );
            }
        }
        if let Some(s) = &self.docker_sock {
            if !s.starts_with('/') {
                bail!("host '{}': docker_sock must be an absolute path: {s}", self.nick);
            }
        }
        let fields = [
            Some(&self.nick),
            Some(&self.model_path),
            self.docker_sock.as_ref(),
            Some(&self.host_home),
            self.rest.as_ref(),
        ];
        for f in fields.into_iter().flatten() {
            if f.is_empty() || f == "-" || f.contains(['\t', '\n', '\r']) {
                bail!(
                    "host '{}': field {f:?} is empty, '-', or contains a tab/newline",
                    self.nick
                );
            }
        }
        self.rest_args()?;
        Ok(())
    }
}

/// Docker container names and ssh aliases we accept: [A-Za-z0-9][A-Za-z0-9_.-]*
pub fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn opt(field: &str) -> Option<String> {
    (field != "-" && !field.is_empty()).then(|| field.to_string())
}

pub fn parse_hosts(text: &str) -> Result<Vec<Host>> {
    let mut hosts: Vec<Host> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        // The old layout had an image column second (`-` or a tag), where model_path now is.
        if f.len() >= 5 && !f[1].starts_with('/') && f[2].starts_with('/') {
            bail!(
                "line {}: hosts.tsv has no image column any more (akao init --image); delete the second column",
                i + 1
            );
        }
        if f.len() < 4 || f.len() > 5 {
            bail!("line {}: expected 4 or 5 tab-separated columns, got {}", i + 1, f.len());
        }
        let host = Host {
            nick: f[0].to_string(),
            model_path: f[1].to_string(),
            docker_sock: opt(f[2]),
            host_home: f[3].to_string(),
            rest: f.get(4).and_then(|r| opt(r)),
        };
        host.validate().with_context(|| format!("line {}", i + 1))?;
        if hosts.iter().any(|h| h.nick == host.nick) {
            bail!("line {}: duplicate host '{}'", i + 1, host.nick);
        }
        hosts.push(host);
    }
    Ok(hosts)
}

pub fn format_hosts(hosts: &[Host]) -> String {
    let dash = |o: &Option<String>| o.clone().unwrap_or_else(|| "-".into());
    let mut out = format!("{HOSTS_HEADER}\n");
    for h in hosts {
        out += &format!(
            "{}\t{}\t{}\t{}\t{}\n",
            h.nick,
            h.model_path,
            dash(&h.docker_sock),
            h.host_home,
            dash(&h.rest)
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Host {
        Host {
            nick: "f19-11".into(),
            model_path: "/mnt/raid/models".into(),
            docker_sock: Some("/data/docker.sock".into()),
            host_home: "/root/akao".into(),
            rest: Some("--shm-size=64g -e 'FOO=a b'".into()),
        }
    }

    #[test]
    fn controller_root_named_shared_and_explicit() {
        let r = |e, n| controller_root(e, n, "2026", "ww49");
        assert_eq!(r(None, None).unwrap(), ("/2026/ww49/controller".into(), "derived"));
        assert_eq!(
            r(None, Some("opus1")).unwrap(),
            ("/2026/ww49/controller/opus1".into(), CONTROLLER_ENV)
        );
        // An explicit root wins over a name, as it wins over the derived year and week.
        assert_eq!(
            r(Some("/2026/ww48/gb_ctl/"), Some("opus1")).unwrap(),
            ("/2026/ww48/gb_ctl".into(), ARTIFACT_ROOT_ENV)
        );
        assert!(r(Some("rel/dir"), None).is_err());
        for bad in [
            "a/b",
            "..",
            ".hidden",
            "-x",
            "123",
            "",
            "a b",
            &"x".repeat(65),
            "repos",
            "bin",
            "misc",
        ] {
            assert!(check_controller_name(bad).is_err(), "{bad:?} accepted");
        }
        let err = format!("{:#}", controller_root(None, Some("misc"), "2026", "ww49").unwrap_err());
        assert!(err.contains("reserved"), "{err}");
        for good in ["opus1", "gpt-oss_2x", "r31261v", "c.2", "misc2", "bins", "Repos"] {
            check_controller_name(good).unwrap();
        }
    }

    #[test]
    fn hosts_roundtrip() {
        let hosts = vec![sample()];
        let text = format_hosts(&hosts);
        assert!(text.starts_with(HOSTS_HEADER));
        assert_eq!(parse_hosts(&text).unwrap(), hosts);
    }

    #[test]
    fn hosts_dash_and_short_rows() {
        let h = parse_hosts("h21-4\t/m\t-\t/home/akao\n").unwrap();
        assert_eq!(h[0].docker_sock(), DEFAULT_DOCKER_SOCK);
        assert_eq!(h[0].rest, None);
    }

    #[test]
    fn host_paths_join_cleanly() {
        let mut h = sample();
        h.host_home = "/root/akao/".into();
        assert!(h.validate().is_ok());
        assert_eq!(h.home(), "/root/akao");
        h.host_home = "/".into();
        assert!(h.validate().is_ok());
        assert_eq!(format!("{}/2026", h.home()), "/2026");
        for bad in ["/a//b", "/a/./b", "/a/../b"] {
            h.host_home = bad.into();
            assert!(h.validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn hosts_reject_bad_rows() {
        assert!(parse_hosts("a\tb\n").is_err());
        assert!(parse_hosts("a\trelative\t-\t/h\n").is_err());
        assert!(parse_hosts("a\t/m\t-\t/h\na\t/m\t-\t/h\n").is_err());
        assert!(parse_hosts("a\t/m\t-\t/h\t'unterminated\n").is_err());
    }

    #[test]
    fn hosts_name_the_removed_image_column() {
        for old in ["a\t-\t/m\t-\t/h\n", "a\timg:tag\t/m\t-\t/h\t--shm-size=64g\n"] {
            let err = format!("{:#}", parse_hosts(old).unwrap_err());
            assert!(err.contains("no image column any more"), "{err}");
        }
    }

    #[test]
    fn rest_args_are_shell_split() {
        assert_eq!(sample().rest_args().unwrap(), ["--shm-size=64g", "-e", "FOO=a b"]);
    }

    #[test]
    fn names() {
        assert!(valid_name("dsv4_exp"));
        assert!(valid_name("h21-17"));
        assert!(!valid_name("_x"));
        assert!(!valid_name("a b"));
        assert!(!valid_name(""));
    }
}
