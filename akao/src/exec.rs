//! Subprocess execution. Every command is echoed before it runs; under --dry-run,
//! mutating commands are only echoed while read-only probes still run.

use anyhow::{bail, Context, Result};
use std::io::Write;
use std::process::{Command, Stdio};

/// The image of the throwaway container `escalate` writes through: small, multi-arch, with
/// GNU tar (`--owner`).
pub const ROOT_HELPER_IMAGE: &str = "ubuntu:24.04";

/// Remote-script prelude for `host_home = home`.  `$S cmd` runs without stdin;
/// `$SI cmd` forwards stdin for tar streams.  Use the root login directly, otherwise
/// passwordless sudo, otherwise docker (the GB300 trays, e21-13) via `ROOT_HELPER_IMAGE`.
/// That throwaway container has no network or logs and mounts only `home` at its original
/// path: every host path akao writes is under it.  Without escalation, run as the login
/// and let unauthorized writes fail.
pub fn escalate(home: &str) -> String {
    let run = format!(r#"docker run --rm --network=none --log-driver=none -v "$H:$H" {ROOT_HELPER_IMAGE}"#);
    format!(
        r#"H={}; akao_root() {{ {run} "$@"; }}; akao_root_i() {{ {} "$@"; }}; if [ "$(id -u)" -eq 0 ]; then S= SI=; elif sudo -n true 2>/dev/null; then S="sudo -n" SI="sudo -n"; elif docker version >/dev/null 2>&1; then S=akao_root SI=akao_root_i; else S= SI=; fi; "#,
        q(home),
        run.replacen("--rm", "--rm -i", 1)
    )
}

/// Shell-quote a single token. Falls back to the raw string if quoting fails.
pub fn q(s: &str) -> String {
    shlex::try_quote(s)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| s.to_string())
}

/// Every akao ssh call carries a command.  A host's RemoteCommand (a login shell exporting
/// another HOME) would conflict with it; RequestTTY force would corrupt binary pipes.
/// Disable both and use hosts.tsv's host_home instead of relying on the login's HOME.
pub const NO_LOGIN_SHELL: [&str; 4] = ["-o", "RemoteCommand=none", "-o", "RequestTTY=no"];

/// Default ssh timeouts: 10 s to connect, or a minute without keepalive replies
/// (sshd restarted, network gone).  Long `akao cp` transfers can survive brief outages;
/// command duration is not limited.  These command-line options override host ssh config.
/// Do not use BatchMode: login may require a manually entered password.
/// $AKAO_SSH replaces the entire default ssh prefix.
pub const FAIL_FAST: [&str; 6] = [
    "-o",
    "ConnectTimeout=10",
    "-o",
    "ServerAliveInterval=15",
    "-o",
    "ServerAliveCountMax=4",
];

pub struct Runner {
    pub dry_run: bool,
    /// ssh argv prefix, from $AKAO_SSH (default "ssh" with FAIL_FAST and akao's -F).
    ssh: Vec<String>,
}

pub fn show(argv: &[String]) -> String {
    shlex::try_join(argv.iter().map(String::as_str)).unwrap_or_else(|_| argv.join(" "))
}

fn command(argv: &[String]) -> Command {
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]);
    c
}

impl Runner {
    pub fn new(dry_run: bool) -> Result<Runner> {
        // If the caller has set AKAO_SSH, use it verbatim (they own the -F too).
        // Otherwise build "ssh <FAIL_FAST> [-F <config>]" from the default, adding -F when
        // <config root>/.ssh/config exists.
        let ssh = match std::env::var("AKAO_SSH") {
            Ok(s) if !s.trim().is_empty() => shlex::split(&s).context("cannot parse $AKAO_SSH")?,
            _ => {
                let mut base = vec!["ssh".to_string()];
                base.extend(FAIL_FAST.map(String::from));
                if let Ok((root, _)) = crate::state::config_root() {
                    let cfg = root.join(".ssh/config");
                    if cfg.exists() {
                        base.extend(["-F".to_string(), cfg.to_string_lossy().into_owned()]);
                    }
                }
                base
            }
        };
        Ok(Runner { dry_run, ssh })
    }

    /// argv for running a POSIX shell script on `nick`.
    pub fn ssh_argv(&self, nick: &str, script: &str) -> Vec<String> {
        let mut argv = self.ssh.clone();
        argv.extend(NO_LOGIN_SHELL.map(String::from));
        argv.extend([nick.into(), "--".into()]);
        argv.push(show(&["sh".into(), "-c".into(), script.into()]));
        argv
    }

    pub fn ssh_config_argv(&self, nick: &str) -> Vec<String> {
        let mut argv = self.ssh.clone();
        argv.extend(["-G".into(), nick.into()]);
        argv
    }

    /// Human-readable form of a command: ssh commands built by ssh_argv print as
    /// `[nick] <script>`, everything else shell-quoted.
    pub fn display(&self, argv: &[String]) -> String {
        let (n, o) = (self.ssh.len(), NO_LOGIN_SHELL.len());
        if argv.len() == n + o + 3
            && argv[..n] == self.ssh[..]
            && argv[n..n + o] == NO_LOGIN_SHELL
            && argv[n + o + 1] == "--"
        {
            if let Some(words) = shlex::split(&argv[n + o + 2]) {
                if let [sh, c, script] = &words[..] {
                    if sh == "sh" && c == "-c" {
                        return format!("[{}] {script}", argv[n + o]);
                    }
                }
            }
        }
        show(argv)
    }

    /// Run a mutating command, streaming its output. Skipped under --dry-run.
    pub fn run(&self, argv: &[String]) -> Result<()> {
        println!("  + {}", self.display(argv));
        if self.dry_run {
            return Ok(());
        }
        let status = command(argv)
            .status()
            .with_context(|| format!("cannot start {}", argv[0]))?;
        if !status.success() {
            bail!("command failed ({status}): {}", show(argv));
        }
        Ok(())
    }

    /// Run a mutating command with already-read input. Skipped under --dry-run.
    pub fn input(&self, argv: &[String], bytes: &[u8]) -> Result<()> {
        println!("  + {} (brief on stdin)", self.display(argv));
        if self.dry_run {
            return Ok(());
        }
        let mut child = command(argv)
            .stdin(Stdio::piped())
            .spawn()
            .with_context(|| format!("cannot start {}", argv[0]))?;
        let written = child.stdin.take().unwrap().write_all(bytes);
        let status = child.wait()?;
        if !status.success() {
            bail!("command failed ({status}): {}", show(argv));
        }
        written.context("sending brief on stdin")
    }

    /// Run `left | right`. Skipped under --dry-run.
    pub fn pipe(&self, left: &[String], right: &[String]) -> Result<()> {
        println!("  + {} | {}", self.display(left), self.display(right));
        if self.dry_run {
            return Ok(());
        }
        let mut l = command(left)
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("cannot start {}", left[0]))?;
        let r_status = command(right)
            .stdin(l.stdout.take().unwrap())
            .status()
            .with_context(|| format!("cannot start {}", right[0]))?;
        let l_status = l.wait()?;
        if !l_status.success() {
            bail!("command failed ({l_status}): {}", show(left));
        }
        if !r_status.success() {
            bail!("command failed ({r_status}): {}", show(right));
        }
        Ok(())
    }

    /// Run a read-only probe (also under --dry-run) and capture stdout.
    /// Returns Ok(None) when the command exits non-zero; its stderr is discarded.
    pub fn probe(&self, argv: &[String]) -> Result<Option<String>> {
        self.capture(argv, Stdio::null())
    }

    /// Like probe, but a non-zero exit is an error and stderr is shown.
    pub fn query(&self, argv: &[String]) -> Result<String> {
        self.capture(argv, Stdio::inherit())?
            .with_context(|| format!("command failed: {}", show(argv)))
    }

    fn capture(&self, argv: &[String], stderr: Stdio) -> Result<Option<String>> {
        println!("  ? {}", self.display(argv));
        let out = command(argv)
            .stdin(Stdio::null())
            .stderr(stderr)
            .output()
            .with_context(|| format!("cannot start {}", argv[0]))?;
        Ok(out
            .status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `script` after `escalate("/h")` for a login of uid `uid` whose `sudo -n` exits
    /// `sudo` and whose `docker` exits `docker`, echoing its arguments.
    fn escalate_as(uid: u32, sudo: i32, docker: i32, script: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let bin = std::env::temp_dir().join(format!(
            "akao-escalate-{uid}-{sudo}-{docker}-{}-{}",
            std::process::id(),
            script.len()
        ));
        std::fs::create_dir_all(&bin).unwrap();
        for (name, body) in [
            ("id", format!("echo {uid}")),
            ("sudo", format!("exit {sudo}")),
            ("docker", format!("[ \"$1\" = version ] || echo \"$*\"; exit {docker}")),
        ] {
            let f = bin.join(name);
            std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let out = Command::new("sh")
            .args(["-c", &format!("{}{script}", escalate("/h"))])
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&bin);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn escalate_uses_sudo_else_docker() {
        let s = "echo \"[$S|$SI]\"";
        assert_eq!(escalate_as(0, 0, 0, s), "[|]");
        assert_eq!(escalate_as(1000, 0, 0, s), "[sudo -n|sudo -n]");
        // No passwordless sudo, but docker (a GB300 tray): a root container.
        assert_eq!(escalate_as(1000, 1, 0, s), "[akao_root|akao_root_i]");
        // Neither: write as the login.
        assert_eq!(escalate_as(1000, 1, 1, s), "[|]");
    }

    #[test]
    fn escalate_through_docker_mounts_only_home() {
        let run = "run --rm --network=none --log-driver=none -v /h:/h ubuntu:24.04";
        // `$S` gets no stdin: it would eat the tar stream meant for the `$SI` after it.
        assert_eq!(
            escalate_as(1000, 1, 0, "$S mkdir -p /h/a"),
            format!("{run} mkdir -p /h/a")
        );
        assert_eq!(
            escalate_as(1000, 1, 0, "$SI tar -xzf - -C /h/a"),
            run.replacen("--rm", "--rm -i", 1) + " tar -xzf - -C /h/a"
        );
    }

    #[test]
    fn ssh_script_is_one_quoted_arg() {
        let r = Runner {
            dry_run: true,
            ssh: vec!["ssh".into()],
        };
        let argv = r.ssh_argv("h", "mkdir -p '/a b'");
        // A host's RemoteCommand (a login shell) never replaces akao's command.
        assert_eq!(
            argv[..7],
            ["ssh", "-o", "RemoteCommand=none", "-o", "RequestTTY=no", "h", "--"]
        );
        // The remote shell must recover exactly sh -c <script> after splitting.
        assert_eq!(shlex::split(&argv[7]).unwrap(), ["sh", "-c", "mkdir -p '/a b'"]);
        assert_eq!(r.display(&argv), "[h] mkdir -p '/a b'");
    }
}
