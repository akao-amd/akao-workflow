//! `akao record <desc> --why <text>`: write the controller's next record, `<root>/NNN_<desc>.sh`,
//! and optionally run it.
//!
//! The root is the console's artifact root (`akao config ls`).  The number is one past the
//! highest `NNN_` entry there (files and directories alike), allocated under an exclusive lock
//! on the root directory, so concurrent records never share a number.  The file starts with the
//! why-comment and a prologue that stops at the first failure (`set -eo pipefail`) and copies
//! all output to `NNN_<desc>.log` beside it, whether akao or a person runs it.

use crate::exec::q;
use crate::state;
use anyhow::{bail, Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Options {
    pub desc: String,
    pub why: String,
    /// The command as arguments; empty means read the record's body from stdin.
    pub command: Vec<String>,
    pub run: bool,
    pub dry_run: bool,
}

/// The record's text: why-comment, logging prologue and body.
pub fn render(name: &str, why: &str, body: &str) -> String {
    let mut s = format!(
        "#!/bin/bash\n\
         # {name}.sh: {why}\n\
         # akao record: stops at the first failure; output also goes to {name}.log.\n\
         set -eo pipefail\n\
         exec > >(tee -a -- \"${{BASH_SOURCE[0]%.sh}}.log\") 2>&1\n\
         _akao_tee=$!\n\
         trap 'rc=$?; exec >&- 2>&-; wait \"$_akao_tee\"; exit \"$rc\"' EXIT\n\
         \n{body}"
    );
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// The highest three-digit record number among `NNN_*` entries of `root` (0 if none).
fn highest(root: &Path) -> Result<u32> {
    let mut last = 0;
    for entry in fs::read_dir(root).with_context(|| format!("cannot list {}", root.display()))? {
        let name = entry?.file_name();
        let b = name.as_encoded_bytes();
        if b.len() > 3 && b[..3].iter().all(u8::is_ascii_digit) && b[3] == b'_' {
            last = last.max(std::str::from_utf8(&b[..3])?.parse()?);
        }
    }
    Ok(last)
}

fn body(opts: &Options) -> Result<String> {
    if !opts.command.is_empty() {
        return Ok(opts.command.iter().map(|a| q(a)).collect::<Vec<_>>().join(" ") + "\n");
    }
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        bail!("give the record's command after `--`, or its lines on stdin");
    }
    let mut s = String::new();
    stdin
        .read_to_string(&mut s)
        .context("cannot read the record's body from stdin")?;
    if s.trim().is_empty() {
        bail!("the record's body on stdin is empty");
    }
    Ok(s)
}

pub fn run(opts: &Options) -> Result<()> {
    if !state::valid_name(&opts.desc) {
        bail!(
            "the record's description must match [A-Za-z0-9][A-Za-z0-9._-]*, got '{}'",
            opts.desc
        );
    }
    let why = opts.why.trim();
    if why.is_empty() || why.contains(['\n', '\r']) {
        bail!("--why must be one non-empty line: why, and who asked");
    }
    let body = body(opts)?;
    let (root, from) = state::artifact_root()?;
    let root = PathBuf::from(root);

    if opts.dry_run {
        let next = if root.is_dir() { highest(&root)? + 1 } else { 1 };
        let name = format!("{next:03}_{}", opts.desc);
        println!(
            "would write {}/{name}.sh (root from {from}; a preview: the number may be taken by then):",
            root.display()
        );
        print!("{}", render(&name, why, &body));
        return Ok(());
    }

    fs::create_dir_all(&root).with_context(|| format!("cannot create the artifact root {}", root.display()))?;
    let (path, name) = {
        let lock = File::open(&root).with_context(|| format!("cannot open {}", root.display()))?;
        lock.lock().with_context(|| format!("cannot lock {}", root.display()))?;
        let next = highest(&root)? + 1;
        if next > 999 {
            bail!("{} has record 999; records are three digits", root.display());
        }
        let name = format!("{next:03}_{}", opts.desc);
        let path = root.join(format!("{name}.sh"));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        f.write_all(render(&name, why, &body).as_bytes())
            .with_context(|| format!("cannot write {}", path.display()))?;
        (path, name)
    }; // the lock is released here
    println!("record {}", path.display());
    if !opts.run {
        return Ok(());
    }
    let status = Command::new("bash")
        .arg(&path)
        .current_dir(&root)
        .status()
        .context("cannot run bash")?;
    if !status.success() {
        let code = status.code().unwrap_or(1);
        eprintln!(
            "akao: record {name} failed (exit {code}); its output is in {}/{name}.log. \
             Keep it; record a retry under the next number and state what changed.",
            root.display()
        );
        std::process::exit(code);
    }
    Ok(())
}
