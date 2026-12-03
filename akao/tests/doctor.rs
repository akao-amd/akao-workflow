//! Test `akao doctor` against a scratch AKAO_CONFIG_ROOT: valid setups pass; failures
//! identify the problem.  Requires /usr/bin/ssh for `ssh -G` only; no network.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The PATH wrapper (utils/ssh), as installed in ~/.local/bin and the home template.
const SSH_WRAPPER: &str = include_str!("../../utils/ssh");

/// Legacy wrapper that did not disable a host's RemoteCommand for command-bearing calls.
const OLD_SSH_WRAPPER: &str = r#"#!/bin/bash
cfg="${AKAO_CONFIG_ROOT:+$AKAO_CONFIG_ROOT/.ssh/config}"
if [ -n "$cfg" ] && [ -f "$cfg" ]; then
    exec /usr/bin/ssh -F "$cfg" "$@"
fi
exec /usr/bin/ssh "$@"
"#;

/// Looks like a private key to the doctor; ssh never reads it (`ssh -G` only).
const FAKE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nnot a key\n-----END OPENSSH PRIVATE KEY-----\n";

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("akao-doctor-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let sb = Sandbox { root };
        let state = sb.state();
        let deploy = sb.root.join("deploy");
        sb.write(
            "state/config.toml",
            &format!("deploy_src = '{}'\ndeploy_paths = 'x'\n", deploy.display()),
        );
        sb.write("state/hosts.tsv", "fakebox\t/m\t-\t/h\n");
        sb.write(
            "state/.ssh/config",
            &format!(
                "Host fakebox\n    HostName 10.9.8.7\n    User akao\n    IdentityFile {}/.ssh/id_ed25519\n",
                state.display()
            ),
        );
        sb.write("state/.ssh/id_ed25519", FAKE_KEY);
        sb.exe("state/container_home/.local/bin/ssh", SSH_WRAPPER);
        sb.write("deploy/x", "");
        sb.exe("repo/oaka/bin/oaka", "#!/bin/sh\necho 'oaka 0.0.0 (test)'\n");
        sb.write("repo/CLAUDE.md", "# akao-workflow\n");
        sb.exe("repo/utils/ssh", SSH_WRAPPER);
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(sb.root.join("repo"))
            .status()
            .unwrap();
        assert!(git.success());
        sb.exe("bin/ssh", SSH_WRAPPER);
        sb.exe("bin/docker", "#!/bin/sh\necho 'Docker version 0.0 (fake)'\n");
        sb.exe("bin-nowrap/docker", "#!/bin/sh\necho 'Docker version 0.0 (fake)'\n");
        assert!(state.is_dir());
        sb
    }

    fn state(&self) -> PathBuf {
        self.root.join("state")
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn exe(&self, rel: &str, text: &str) {
        self.write(rel, text);
        fs::set_permissions(self.root.join(rel), fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// `akao doctor` with `bin_dir` first on PATH (system dirs after it).
    fn doctor(&self, bin_dir: &str, config_root: Option<&Path>) -> (i32, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_akao"));
        c.arg("doctor")
            .env("PATH", format!("{}:/usr/bin:/bin", self.root.join(bin_dir).display()))
            .env_remove("AKAO_ARTIFACT_ROOT")
            .env_remove("AKAO_CONTROLLER")
            .env("AKAO_REPO_ROOT", self.root.join("repo"));
        match config_root {
            Some(r) => c.env("AKAO_CONFIG_ROOT", r),
            None => c.env_remove("AKAO_CONFIG_ROOT"),
        };
        let out: Output = c.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), text)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn have_ssh() -> bool {
    let ok = Path::new("/usr/bin/ssh").exists();
    if !ok {
        eprintln!("skipped: no /usr/bin/ssh");
    }
    ok
}

#[test]
fn sound_setup_passes() {
    if !have_ssh() {
        return;
    }
    let sb = Sandbox::new("ok");
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 0, "{out}");
    for want in [
        &format!("ok    config root    {} (AKAO_CONFIG_ROOT)", sb.state().display()),
        "ok    hosts          fakebox",
        &format!("ok    credentials    {}/.ssh: config, id_ed25519", sb.state().display()),
        "resolves every host through",
        "ok    oaka",
        "ok    docker",
        "ok    repo",
        "ok    home template",
    ] {
        assert!(out.contains(want), "{want:?} not in {out}");
    }
    // Both wrappers are utils/ssh as it is (the controller's warnings depend on the machine).
    assert!(!out.contains("warn  ssh") && !out.contains("warn  home"), "{out}");
}

#[test]
fn the_config_root_defaults_to_the_checkouts_state() {
    if !have_ssh() {
        return;
    }
    let sb = Sandbox::new("default");
    let state = sb.root.join("repo/.state");
    // The IdentityFile names where the state was: moving it without the config fails.
    fs::rename(sb.state(), &state).unwrap();
    let (code, out) = sb.doctor("bin", None);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  credentials"), "{out}");
    assert!(out.contains("names IdentityFile"), "{out}");
    sb.write(
        "repo/.state/.ssh/config",
        &format!(
            "Host fakebox\n    HostName 10.9.8.7\n    IdentityFile {}/.ssh/id_ed25519\n",
            state.display()
        ),
    );
    // The wrapper on PATH finds the same config with AKAO_CONFIG_ROOT unset.
    let (code, out) = sb.doctor("bin", None);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("ok    config root    {} (default)", state.display())),
        "{out}"
    );
    assert!(out.contains("resolves every host through"), "{out}");
}

#[test]
fn credentials_must_be_in_the_config_root() {
    let sb = Sandbox::new("creds");
    sb.write(
        "state/.ssh/config",
        "Host fakebox\n    HostName 10.9.8.7\n    IdentityFile ~/.ssh/nowhere_akao_test\n",
    );
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  credentials"), "{out}");
    assert!(out.contains("/.ssh/nowhere_akao_test that does not exist"), "{out}");

    sb.write("state/.ssh/config", "Host fakebox\n    HostName 10.9.8.7\n");
    fs::remove_file(sb.state().join(".ssh/id_ed25519")).unwrap();
    sb.write("state/.ssh/id_ed25519.pub", "ssh-ed25519 AAAA test\n");
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  credentials    no private key in"), "{out}");

    fs::remove_dir_all(sb.state().join(".ssh")).unwrap();
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  credentials    no "), "{out}");
    assert!(out.contains("/.ssh/config: akao's ssh config"), "{out}");
}

#[test]
fn an_outdated_wrapper_is_warned() {
    let sb = Sandbox::new("stale");
    sb.exe("state/container_home/.local/bin/ssh", OLD_SSH_WRAPPER);
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("warn  home template"), "{out}");
    assert!(out.contains("differs from"), "{out}");
}

#[test]
fn ssh_without_the_wrapper_fails() {
    if !have_ssh() {
        return;
    }
    let sb = Sandbox::new("nowrap");
    let (code, out) = sb.doctor("bin-nowrap", Some(&sb.state()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  ssh            /usr/bin/ssh ignores"), "{out}");
    assert!(out.contains("for fakebox"), "{out}");
}

#[test]
fn a_login_shell_host_needs_the_wrapper_that_turns_it_off() {
    if !have_ssh() {
        return;
    }
    // f19-11's entry: a login shell with another HOME, a forced tty.
    let sb = Sandbox::new("loginshell");
    sb.write(
        "state/.ssh/config",
        "Host fakebox\n    HostName 10.9.8.7\n    User root\n    RemoteCommand export HOME=/root/akao; exec bash -l\n    \
         RequestTTY force\n",
    );
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 0, "{out}");
    sb.exe("bin/ssh", OLD_SSH_WRAPPER);
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("FAIL  ssh            fakebox has a RemoteCommand that"),
        "{out}"
    );
    assert!(out.contains("utils/ssh"), "{out}");
}

#[test]
fn the_wrapper_keeps_a_login_shell_only_without_a_command() {
    if !have_ssh() {
        return;
    }
    let sb = Sandbox::new("wrapper");
    sb.write(
        "state/.ssh/config",
        "Host fakebox\n    HostName 10.9.8.7\n    RemoteCommand exec bash -l\n    RequestTTY force\n",
    );
    let g = |args: &[&str]| {
        let out = Command::new(sb.root.join("bin/ssh"))
            .args(args)
            .env("AKAO_CONFIG_ROOT", sb.state())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let login = |args: &[&str]| g(args).lines().any(|l| l.starts_with("remotecommand "));
    assert!(login(&["-G", "fakebox"]), "an interactive login keeps it");
    assert!(
        login(&["-G", "-l", "root", "fakebox"]),
        "an option's value is not a command"
    );
    // docker's transport and akao's calls carry a command: no login shell, no forced tty.
    for args in [
        &[
            "-G",
            "-o",
            "ConnectTimeout=30",
            "-T",
            "--",
            "fakebox",
            "docker",
            "system",
            "dial-stdio",
        ][..],
        &["-G", "fakebox", "--", "sh", "-c", "true"],
        &["-G", "-p", "22", "fakebox", "true"],
    ] {
        let out = g(args);
        assert!(!out.lines().any(|l| l.starts_with("remotecommand ")), "{args:?}: {out}");
        assert!(!out.contains("requesttty force"), "{args:?}: {out}");
    }
}

#[test]
fn missing_pieces_are_named() {
    let sb = Sandbox::new("missing");
    let (code, out) = sb.doctor("bin", None);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&format!(
            "FAIL  config root    {}/.state is not a directory",
            sb.root.join("repo").display()
        )),
        "{out}"
    );

    fs::remove_file(sb.root.join("repo/oaka/bin/oaka")).unwrap();
    fs::remove_file(sb.root.join("deploy/x")).unwrap();
    fs::remove_dir_all(sb.state().join("container_home")).unwrap();
    fs::remove_file(sb.root.join("repo/CLAUDE.md")).unwrap();
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  deploy         missing under"), "{out}");
    assert!(out.contains("FAIL  oaka"), "{out}");
    assert!(out.contains("FAIL  home template"), "{out}");
    assert!(out.contains("FAIL  repo"), "{out}");
}

#[test]
fn controller_prerequisites_are_reported() {
    let sb = Sandbox::new("controller");
    let (code, out) = sb.doctor("bin", Some(&sb.state()));
    assert_eq!(code, 0, "{out}");
    // Not on the sandbox's PATH (system dirs aside): warned, never fatal.
    assert!(out.contains("artifact root  /"), "{out}");
    assert!(out.contains("(derived)"), "{out}");
    assert!(
        out.contains("shared by every unnamed controller: start one with AKAO_CONTROLLER=<name>"),
        "{out}"
    );
    assert!(out.contains(" inferencex "), "{out}");
    // What akao mirror --dashboard reads the dashboard with.
    assert!(out.contains("ok    curl           /"), "{out}");
    // A relative AKAO_ARTIFACT_ROOT is an error everywhere akao reads it.
    let out = Command::new(env!("CARGO_BIN_EXE_akao"))
        .arg("doctor")
        .env("PATH", format!("{}:/usr/bin:/bin", sb.root.join("bin").display()))
        .env("AKAO_CONFIG_ROOT", sb.state())
        .env("AKAO_ARTIFACT_ROOT", "relative/dir")
        .env_remove("AKAO_CONTROLLER")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains("FAIL  artifact root  AKAO_ARTIFACT_ROOT=relative/dir must be an absolute path"),
        "{text}"
    );
    let ok = Command::new(env!("CARGO_BIN_EXE_akao"))
        .arg("doctor")
        .env("PATH", format!("{}:/usr/bin:/bin", sb.root.join("bin").display()))
        .env("AKAO_CONFIG_ROOT", sb.state())
        .env("AKAO_ARTIFACT_ROOT", &sb.root)
        .env_remove("AKAO_CONTROLLER")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&ok.stdout);
    assert!(
        text.contains(&format!(
            "ok    artifact root  {} (AKAO_ARTIFACT_ROOT)",
            sb.root.display()
        )),
        "{text}"
    );
}

#[test]
fn a_named_controller_keeps_its_own_record() {
    let sb = Sandbox::new("named_controller");
    let run = |name: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_akao"))
            .arg("doctor")
            .env("PATH", format!("{}:/usr/bin:/bin", sb.root.join("bin").display()))
            .env("AKAO_CONFIG_ROOT", sb.state())
            .env_remove("AKAO_ARTIFACT_ROOT")
            .env("AKAO_CONTROLLER", name)
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
    };
    // AKAO_CONTROLLER=<name>: the record is /<year>/<week>/controller/<name>, not the shared one.
    let (code, text) = run("opus1");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("/controller/opus1 (AKAO_CONTROLLER)"), "{text}");
    assert!(!text.contains("shared by every unnamed controller"), "{text}");
    // A name that is not one plain path component fails, naming the rule.
    let (code, text) = run("../x");
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("FAIL  artifact root  AKAO_CONTROLLER=../x is not a controller name"),
        "{text}"
    );
}
