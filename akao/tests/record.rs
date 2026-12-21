//! `akao record` in a scratch artifact root: numbering, locking, the record's text and `--run`.
mod common;
use common::{output, text, Sandbox};
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

/// Run akao with `stdin` as its standard input.
fn with_stdin(mut c: Command, stdin: &str) -> (i32, String) {
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn records_take_the_next_number_after_files_and_dirs_and_state_why() {
    let s = Sandbox::new("record-next");
    s.put("worker/002_init_a.sh", "# old\n");
    fs::create_dir(s.path("worker/010_team")).unwrap();
    s.put("worker/0099_four_digits.sh", "");
    s.put("worker/123notarecord", "");
    fs::create_dir(s.path("worker/opus")).unwrap();
    let (code, out) = s.run(&[
        "record",
        "init_x",
        "--why",
        "a DSV4 worker for the fp4 task (user, 12-21)",
        "--",
        "akao",
        "init",
        "n10-17",
        "x",
        "--image",
        "a b'$HOME",
    ]);
    assert_eq!(code, 0, "{out}");
    let path = s.path("worker/011_init_x.sh");
    assert_eq!(out.trim(), format!("record {}", path.display()));
    let body = text(&path);
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(lines[0], "#!/bin/bash");
    assert_eq!(
        lines[1],
        "# 011_init_x.sh: a DSV4 worker for the fp4 task (user, 12-21)"
    );
    assert!(body.contains("set -eo pipefail\n"), "{body}");
    // The command line is quoted so that bash reads back exactly the given arguments.
    let echo = Command::new("bash")
        .args(["-c", &format!("printf '%s\\n' {}", lines.last().unwrap())])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&echo.stdout),
        "akao\ninit\nn10-17\nx\n--image\na b'$HOME\n"
    );
    assert!(!s.path("worker/011_init_x.log").exists());
}

#[test]
fn the_body_can_come_from_stdin_and_dry_run_writes_nothing() {
    let s = Sandbox::new("record-stdin");
    let (code, out) = with_stdin(
        s.command(&["record", "two_steps", "--why", "w (controller)", "--dry-run"]),
        "echo one\necho two",
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("would write ") && out.contains("/001_two_steps.sh"),
        "{out}"
    );
    assert!(out.ends_with("echo one\necho two\n"), "{out}");
    assert_eq!(fs::read_dir(s.path("worker")).unwrap().count(), 0);
    let (code, out) = with_stdin(
        s.command(&["record", "two_steps", "--why", "w"]),
        "echo one\necho two\n",
    );
    assert_eq!(code, 0, "{out}");
    assert!(text(s.path("worker/001_two_steps.sh")).ends_with("\necho one\necho two\n"));
}

#[test]
fn run_logs_output_and_returns_the_failing_status() {
    let s = Sandbox::new("record-run");
    let (code, out) = with_stdin(
        s.command(&["record", "ok", "--why", "w", "--run"]),
        "echo out; echo err >&2; pwd\n",
    );
    assert_eq!(code, 0, "{out}");
    let log = text(s.path("worker/001_ok.log"));
    assert_eq!(log, format!("out\nerr\n{}\n", s.path("worker").display()));
    // A pipeline's failure is not hidden, and nothing after it runs.
    let (code, out) = with_stdin(
        s.command(&["record", "fails", "--why", "w", "--run"]),
        "echo before\nfalse | cat\necho after\n",
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("record 002_fails failed (exit 1)"), "{out}");
    assert_eq!(text(s.path("worker/002_fails.log")), "before\n");
    let (code, out) = s.run(&[
        "record",
        "seven",
        "--why",
        "w",
        "--run",
        "--",
        "bash",
        "-c",
        "echo x; exit 7",
    ]);
    assert_eq!(code, 7, "{out}");
    assert_eq!(text(s.path("worker/003_seven.log")), "x\n");
    // Rerunning the file by hand appends to the same log.
    let status = Command::new("bash")
        .arg(s.path("worker/001_ok.sh"))
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    assert_eq!(text(s.path("worker/001_ok.log")).matches("out\n").count(), 2);
}

#[test]
fn concurrent_records_get_distinct_numbers() {
    let s = Sandbox::new("record-race");
    let children: Vec<_> = (0..12)
        .map(|i| {
            s.command(&["record", &format!("r{i}"), "--why", "race", "--", "true"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for c in children {
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }
    let mut numbers: Vec<String> = fs::read_dir(s.path("worker"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy()[..3].to_string())
        .collect();
    numbers.sort();
    let expected: Vec<String> = (1..=12).map(|n| format!("{n:03}")).collect();
    assert_eq!(numbers, expected);
}

#[test]
fn record_rejects_bad_inputs_and_exhausted_numbering() {
    let s = Sandbox::new("record-invalid");
    for desc in ["../escape", "bad desc", ""] {
        let (code, out) = s.run(&["record", desc, "--why", "w", "--", "true"]);
        assert_ne!(code, 0, "{desc:?}: {out}");
        assert!(out.contains("description must match"), "{out}");
    }
    for why in ["", "  ", "two\nlines"] {
        let (code, out) = s.run(&["record", "x", "--why", why, "--", "true"]);
        assert_ne!(code, 0, "{why:?}: {out}");
        assert!(out.contains("--why must be one non-empty line"), "{out}");
    }
    let (code, out) = s.run(&["record", "x", "--why", "w", "--run", "--dry-run", "--", "true"]);
    assert_ne!(code, 0, "{out}");
    let (code, out) = with_stdin(s.command(&["record", "x", "--why", "w"]), " \n");
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("empty"), "{out}");
    assert_eq!(fs::read_dir(s.path("worker")).unwrap().count(), 0);
    s.put("worker/999_last.sh", "");
    let (code, out) = s.run(&["record", "x", "--why", "w", "--", "true"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("record 999"), "{out}");
    let (code, out) = output(
        s.command(&["record", "x", "--why", "w", "--", "true"])
            .env("AKAO_ARTIFACT_ROOT", "rel"),
    );
    assert_ne!(code, 0, "{out}");
}
