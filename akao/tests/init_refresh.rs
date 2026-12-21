//! Optional-image refresh preserves adoption, query failures and dry-run invariants.
mod common;
#[path = "common/init.rs"]
mod fixture;
use common::output;

#[test]
fn keep_infx_selects_verification_without_a_fetch_or_checkout() {
    let s = fixture::sandbox("keep-infx");
    let (code, out) = s.run(&[
        "init",
        "fakebox",
        "worker",
        "--image",
        "img:test",
        "--keep-infx",
        "--dry-run",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("--keep-infx requires an existing InferenceX checkout"),
        "{out}"
    );
    assert!(out.contains("kept InferenceX at %H %s (--keep-infx)"), "{out}");
    assert!(!out.contains("git clone -q --filter=blob:none"), "{out}");
    assert!(!out.contains("could not check out origin/main"), "{out}");
}

#[test]
fn refreshing_adopts_the_existing_image_and_pinned_or_legacy_root() {
    for pinned in [false, true] {
        let s = fixture::sandbox(if pinned { "refresh-pinned" } else { "refresh-legacy" });
        let root = format!("/{}/ww07/worker", fixture::year());
        let old = fixture::existing(&s, "img:old", &root, pinned);
        let (code, out) = output(
            s.command(&["init", "fakebox", "worker", "--dry-run"])
                .env("FAKE_EXISTING", &old),
        );
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("exists: image img:old"), "{out}");
        assert!(out.contains(&format!("artifact root {root}")), "{out}");
        assert!(out.contains("reusing running akao_worker"), "{out}");
        assert!(!s.events("docker.jsonl").iter().any(|a| a
            .iter()
            .any(|x| ["run", "start", "use", "create"].contains(&x.as_str()))));
    }
}

#[test]
fn missing_or_empty_images_fail_before_any_mutation() {
    let s = fixture::sandbox("refresh-missing");
    let (code, out) = s.run(&["init", "fakebox", "worker", "--dry-run"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("does not exist on fakebox: give --image"), "{out}");
    assert!(s.events("docker.jsonl").iter().any(|a| a.contains(&"ps".into())));
    for image in ["", "  "] {
        let before = s.events("docker.jsonl").len();
        let (code, out) = s.run(&["init", "fakebox", "worker", "--image", image, "--dry-run"]);
        assert_ne!(code, 0, "{out}");
        assert!(out.contains("--image is empty"), "{out}");
        assert_eq!(s.events("docker.jsonl").len(), before);
    }
}

#[test]
fn refresh_rejects_conflicting_requests_and_a_replaced_container() {
    let s = fixture::sandbox("refresh-conflict");
    let root = format!("/{}/ww07/worker", fixture::year());
    let old = fixture::existing(&s, "img:old", &root, true);
    for extra in [
        vec!["--image", "img:new"],
        vec!["--week", "ww08"],
        vec!["--artifact-root", "/2026/elsewhere"],
    ] {
        let mut args = vec!["init", "fakebox", "worker", "--dry-run"];
        args.extend(extra);
        let (code, out) = output(s.command(&args).env("FAKE_EXISTING", &old));
        assert_ne!(code, 0, "{out}");
    }
    let (code, out) = output(
        s.command(&["init", "fakebox", "worker", "--dry-run"])
            .env("FAKE_EXISTING", &old)
            .env("FAKE_REPLACED", "new-id"),
    );
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("changed since step 1"), "{out}");
}

#[test]
fn unreadable_docker_or_inspection_is_never_reported_as_an_absent_worker() {
    for flag in ["FAKE_PS_DENIED", "FAKE_INSPECT_DENIED"] {
        let s = fixture::sandbox(flag);
        let root = format!("/{}/ww07/worker", fixture::year());
        let old = fixture::existing(&s, "img:old", &root, true);
        let (code, out) = output(
            s.command(&["init", "fakebox", "worker", "--dry-run"])
                .env("FAKE_EXISTING", old)
                .env(flag, "1"),
        );
        assert_ne!(code, 0, "{out}");
        assert!(!out.contains("does not exist"), "{out}");
    }
}

#[test]
fn serving_workers_refuse_refresh_before_writes_and_force_is_explicit() {
    for processes in [
        "python3 -m sglang.launch_server --port 29911",
        "/opt/venv/bin/vllm serve /model/m",
        "python -m atom.entrypoints.openai_server",
        "bash /task/scripts/stack.sh",
    ] {
        let s = fixture::sandbox("refresh-serving");
        let root = format!("/{}/ww07/worker", fixture::year());
        let old = fixture::existing(&s, "img:old", &root, true);
        let (code, out) = output(
            s.command(&["init", "fakebox", "worker", "--skip-setup"])
                .env("FAKE_EXISTING", &old)
                .env("FAKE_WORKER_PROCESSES", processes),
        );
        assert_ne!(code, 0, "{out}");
        assert!(out.contains("serving or stack processes"), "{out}");
        assert!(!s
            .events("ssh.jsonl")
            .iter()
            .flatten()
            .any(|arg| arg.contains("mkdir -p")));
        let (code, out) = output(
            s.command(&["init", "fakebox", "worker", "--skip-setup", "--force"])
                .env("FAKE_EXISTING", &old)
                .env("FAKE_WORKER_PROCESSES", processes),
        );
        assert_eq!(code, 0, "{out}");
        assert!(s
            .events("ssh.jsonl")
            .iter()
            .flatten()
            .any(|arg| arg.contains("mkdir -p")));
    }
}

#[test]
fn refresh_process_checks_preserve_errors_and_skip_stopped_workers() {
    let s = fixture::sandbox("refresh-processes");
    let root = format!("/{}/ww07/worker", fixture::year());
    let old = fixture::existing(&s, "img:old", &root, true);
    let args = ["init", "fakebox", "worker", "--dry-run"];
    let (code, out) = output(
        s.command(&args)
            .env("FAKE_EXISTING", &old)
            .env("FAKE_PROCESS_DENIED", "1"),
    );
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("cannot check existing worker processes"), "{out}");
    let (code, out) = output(
        s.command(&args)
            .env("FAKE_EXISTING", &old)
            .env("FAKE_PROCESS_DENIED", "1")
            .env("FAKE_RUNNING", "false"),
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = output(s.command(&args).env("FAKE_EXISTING", &old).env(
        "FAKE_WORKER_PROCESSES",
        "claude -p discuss python3 -m sglang.launch_server\nbash -c cat /task/scripts/stack.sh",
    ));
    assert_eq!(code, 0, "{out}");
    let (code, out) = output(
        s.command(&[
            "init",
            "fakebox",
            "worker",
            "--force",
            "--image",
            "img:different",
            "--dry-run",
        ])
        .env("FAKE_EXISTING", &old),
    );
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("image"), "{out}");
}
