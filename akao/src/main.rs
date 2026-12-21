mod cp;
mod dashboard;
mod doctor;
mod exec;
mod init;
mod mirror;
mod open;
mod record;
mod rm;
mod state;
mod task;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use state::{Host, State};

/// Local driver: initialize and control worker containers on remote boxes.
///
/// State lives in $AKAO_CONFIG_ROOT or, if unset, the checkout's .state/
/// (config.toml, hosts.tsv, .ssh/, container_home/).
#[derive(Parser)]
#[command(version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("AKAO_GIT_SHA"), ")"))]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Copy a path from one box to another (or local <-> remote)
    ///
    /// Addresses are `nick:rel-path` (relative to <host_home>/<year>) or a bare
    /// local path.  The source basename is placed inside the destination directory.
    /// Files are always overwritten; nothing is deleted.
    ///
    /// A destination of `nick:` alone preserves the source's relative path, so the boxes'
    /// trees still merge when rsync'd together.  Typical use:
    ///
    ///   akao cp h21-5:ww42/a0/0003_x f19-17:      # -> f19-17:ww42/a0/0003_x
    ///
    ///   akao cp h21-5:ww42/a0 f19-17:             # -> f19-17:ww42/a0
    ///
    ///   akao cp h21-5:ww42/a0/0003_x :            # -> /<year>/ww42/a0/0003_x on this machine
    ///
    /// A local source must then lie under /<year>/.  An explicit destination path is taken as
    /// given (`..` included); the copy lands inside it.
    Cp {
        /// Source address: `nick:rel-path` or a local path
        src: String,
        /// Destination address: `nick:` (the source's path), `:` (the source's path on this
        /// machine), `nick:rel-path` or a local path
        dst: String,
        /// Print the commands without running them
        #[arg(long)]
        dry_run: bool,
    },
    /// Initialize worker container akao_<name> on a remote host
    Init {
        /// Host nick (a row in hosts.tsv, an ssh Host alias)
        nick: String,
        /// Container name, without the akao_ prefix
        name: String,
        /// Container image; required for a new container.  If omitted, refresh an existing
        /// akao_<name> with its current image.  Fails if an existing container does not match
        /// the requested image
        #[arg(long)]
        image: Option<String>,
        /// Bypass the advisory refusal to refresh a serving worker
        #[arg(long)]
        force: bool,
        #[command(flatten)]
        flags: InitFlags,
    },
    /// Retire workers: stop and remove akao_<name>... on a box (their artifact roots stay)
    ///
    /// An absent container is reported, not an error. The console's tmux windows are left
    /// alone; their `docker exec` ends with the container.
    Rm {
        /// Host nick (a row in hosts.tsv)
        nick: String,
        /// Container names, without the akao_ prefix
        #[arg(required = true)]
        names: Vec<String>,
        /// Also remove their container homes (<host_home>/container_home/akao_<name>), including
        /// the worker's clone, tools and agent history, unless a container still mounts one
        #[arg(long)]
        home: bool,
        /// Print the commands that would change anything instead of running them
        #[arg(long)]
        dry_run: bool,
    },
    /// Create a worker's next task dir <root>/<NNNN>_<desc>, optionally with a brief
    ///
    /// <root> is the container's artifact root.  NNNN is the highest number there plus one
    /// (0001 if none), or --number.  Prints the directory to name in the task message
    /// and use for the worker's agent (`akao open --cwd`).
    Task {
        /// Host nick (a row in hosts.tsv)
        nick: String,
        /// Container name, without the akao_ prefix
        name: String,
        /// Task description used as the dir name's tail ([A-Za-z0-9][A-Za-z0-9._-]*)
        desc: String,
        /// The task number to use (four digits, e.g. one the user gave), not the next one
        #[arg(long, value_name = "NNNN")]
        number: Option<String>,
        /// Local file to copy into the task dir as BRIEF.md
        #[arg(long, value_name = "FILE")]
        brief: Option<String>,
        /// Print the directory that would be created, without creating it
        #[arg(long)]
        dry_run: bool,
    },
    /// Open the worker's agent (claude in akao_<name>) in a new tmux window named <name>
    ///
    /// The window runs `docker -H ssh://<nick> exec -it akao_<name> bash -lc 'exec claude
    /// --add-dir $AKAO_REPO_ROOT'` with this AKAO_CONFIG_ROOT.  Fails if the session already
    /// has a window with that name.  Handle any agent trust dialog and the handshake yourself.
    Open {
        /// Host nick (a row in hosts.tsv)
        nick: String,
        /// Container name, without the akao_ prefix; also the window's name
        name: String,
        /// Start the agent in this directory of the container (a task dir from `akao task`)
        #[arg(long, value_name = "DIR")]
        cwd: Option<String>,
        /// Resume that directory's latest conversation (`claude --continue`)
        #[arg(long = "continue", conflicts_with = "resume")]
        resume_latest: bool,
        /// Resume this conversation (`claude --resume <id>`)
        #[arg(long, value_name = "ID")]
        resume: Option<String>,
        /// tmux session to open the window in [default: the current one]
        #[arg(long)]
        session: Option<String>,
        /// Bypass the advisory same-cwd live-agent check
        #[arg(long)]
        force: bool,
        /// Print the commands that would change anything instead of running them
        #[arg(long)]
        dry_run: bool,
    },
    /// Prepare a worker for one InferenceX benchmark config (init with its image, plus a brief)
    ///
    /// Reads InferenceX *master.yaml entries at --rev from this machine's clone (config
    /// infx_local).  With --dashboard, reads measured results instead (config infx_dashboard):
    /// a curve's latest run, its image, commit and server logs.
    /// Without a host, lists matches or previews the brief.
    #[command(
        after_help = "Examples:\n  akao mirror --conf gptoss,mi355 --rev 4699ab81a^     # list\n  \
                            akao mirror h21-17 --conf gptoss,mi355,atom --rev 4699ab81a^\n  \
                            akao mirror --dashboard --conf mi355,vllm             # the dashboard's curves\n  \
                            akao mirror n10-17 --dashboard --conf gptoss,mi355,vllm"
    )]
    Mirror {
        /// Host nick for the worker; omit to list or preview
        nick: Option<String>,
        /// Container name, without the akao_ prefix [default: the entry's name]
        name: Option<String>,
        /// Comma-separated terms that name one entry (parts of its name, runner, framework,
        /// model), or the entry's full name
        #[arg(long, value_name = "TERMS")]
        conf: String,
        /// InferenceX revision from which to read configs
        #[arg(long, default_value = "HEAD", conflicts_with = "dashboard")]
        rev: String,
        /// Mirror measured InferenceX dashboard results instead of this machine's clone config
        #[arg(long)]
        dashboard: bool,
        /// The dashboard's data as of this date (YYYY-MM-DD) [default: the latest]
        #[arg(long, value_name = "YYYY-MM-DD", requires = "dashboard")]
        date: Option<String>,
        /// The curve's GitHub Actions run to mirror [default: its latest]
        #[arg(long, value_name = "ID", requires = "dashboard")]
        run: Option<String>,
        /// Bypass init's advisory serving/stack process check
        #[arg(long)]
        force: bool,
        #[command(flatten)]
        flags: InitFlags,
    },
    /// Write your next record <root>/NNN_<desc>.sh, print its path, and optionally run it
    ///
    /// <root> is your artifact root (`akao config ls`).  NNN is one past the highest NNN_ entry
    /// there, allocated under a lock.  The file states why, stops at the first failure
    /// (`set -eo pipefail`) and copies its output to NNN_<desc>.log.  The command comes after
    /// `--` or, as lines, on stdin:
    ///
    ///   akao record init_dsv4 --why "fp4 indexer worker (user, 10-09)" -- akao init n10-17 dsv4 --image <tag>
    Record {
        /// Record description used as the file name's tail ([A-Za-z0-9][A-Za-z0-9._-]*)
        desc: String,
        /// The first comment: why, and who asked (one line)
        #[arg(long, value_name = "TEXT")]
        why: String,
        /// Run the record with bash in the root; akao exits with its status
        #[arg(long)]
        run: bool,
        /// Print the record that would be written, without writing it
        #[arg(long, conflicts_with = "run")]
        dry_run: bool,
        /// The command, if not on stdin
        #[arg(last = true, value_name = "COMMAND")]
        command: Vec<String>,
    },
    /// Manage the remote host table (hosts.tsv)
    #[command(subcommand)]
    Host(HostCmd),
    /// Show or change settings (config.toml)
    #[command(subcommand)]
    Config(ConfigCmd),
    /// Check this machine's prerequisites for akao (read-only)
    Doctor,
}

/// What `init` and `mirror` share.
#[derive(clap::Args)]
struct InitFlags {
    /// Work week in the artifact root /<year>/<week>/<name> [default: today's ISO week]
    #[arg(long, conflicts_with = "artifact_root")]
    week: Option<String>,
    /// The worker's artifact root, under /<year>/ [default: /<year>/<week>/<name>];
    /// pinned into the container as $AKAO_ARTIFACT_ROOT and its working directory
    #[arg(long, value_name = "DIR")]
    artifact_root: Option<String>,
    /// Skip the control-plane deploy and the package/agent installation
    #[arg(long)]
    skip_setup: bool,
    /// Keep the box's existing shared InferenceX checkout; do not fetch or change its revision
    #[arg(long)]
    keep_infx: bool,
    /// Print the commands that would change anything instead of running them
    #[arg(long)]
    dry_run: bool,
}

#[derive(Subcommand)]
enum HostCmd {
    /// List known hosts
    Ls,
    /// Add a host (or replace it with --force)
    Add {
        /// ssh Host alias from ~/.ssh/config
        nick: String,
        /// Host home directory (absolute); holds <year>/ and container_home/
        #[arg(long)]
        home: String,
        /// Model directory on the host (absolute), mounted as /model
        #[arg(long)]
        model: String,
        /// Docker socket on the host [default: /var/run/docker.sock]
        #[arg(long)]
        sock: Option<String>,
        /// Extra `docker run` args appended to the skeleton, as one shell-quoted string
        #[arg(long, allow_hyphen_values = true)]
        rest: Option<String>,
        /// Replace an existing entry
        #[arg(long)]
        force: bool,
    },
    /// Remove a host
    Rm { nick: String },
}

#[derive(Subcommand)]
enum ConfigCmd {
    /// Show every setting with its effective value
    Ls,
    /// Print one setting's effective value
    Get { key: String },
    /// Set a setting
    Set { key: String, value: String },
    /// Revert a setting to its default
    Unset { key: String },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("akao: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Doctor => return doctor::run(), // reports a missing config root itself
        Cmd::Record {
            desc,
            why,
            run,
            dry_run,
            command,
        } => {
            // Needs only the artifact root, not akao's config.
            return record::run(&record::Options {
                desc,
                why,
                command,
                run,
                dry_run,
            });
        }
        _ => {}
    }
    let mut state = State::load()?;
    match cli.cmd {
        Cmd::Cp { src, dst, dry_run } => {
            let runner = exec::Runner::new(dry_run)?;
            cp::run(&state, &runner, &src, &dst)
        }
        Cmd::Init {
            nick,
            name,
            image,
            force,
            flags,
        } => {
            let runner = exec::Runner::new(flags.dry_run)?;
            let mut options = flags.options(nick, name, image);
            options.force = force;
            init::run(&state, &runner, &options)?;
            Ok(())
        }
        Cmd::Rm {
            nick,
            names,
            home,
            dry_run,
        } => {
            let runner = exec::Runner::new(dry_run)?;
            rm::run(&state, &runner, &rm::Options { nick, names, home })
        }
        Cmd::Task {
            nick,
            name,
            desc,
            number,
            brief,
            dry_run,
        } => {
            let runner = exec::Runner::new(dry_run)?;
            task::run(
                &state,
                &runner,
                &task::Options {
                    nick,
                    name,
                    desc,
                    number,
                    brief,
                },
            )
        }
        Cmd::Open {
            nick,
            name,
            cwd,
            resume_latest,
            resume,
            session,
            force,
            dry_run,
        } => {
            let runner = exec::Runner::new(dry_run)?;
            open::run(
                &state,
                &runner,
                &open::Options {
                    nick,
                    name,
                    cwd,
                    resume_latest,
                    resume,
                    session,
                    force,
                },
            )
        }
        Cmd::Mirror {
            nick,
            name,
            conf,
            rev,
            dashboard,
            date,
            run,
            force,
            flags,
        } => {
            if nick.is_none()
                && (flags.week.is_some()
                    || flags.artifact_root.is_some()
                    || flags.skip_setup
                    || flags.keep_infx
                    || force)
            {
                bail!("--week, --artifact-root, --skip-setup, --keep-infx and --force apply when bringing a worker up: give a <nick>");
            }
            let runner = exec::Runner::new(flags.dry_run)?;
            mirror::run(
                &state,
                &runner,
                &mirror::Options {
                    conf,
                    rev: Some(rev),
                    dashboard,
                    date,
                    run,
                    nick,
                    name,
                    week: flags.week,
                    artifact_root: flags.artifact_root,
                    skip_setup: flags.skip_setup,
                    keep_infx: flags.keep_infx,
                    force,
                },
            )
        }
        Cmd::Host(cmd) => host_cmd(&state, cmd),
        Cmd::Config(cmd) => config_cmd(&mut state, cmd),
        Cmd::Doctor | Cmd::Record { .. } => unreachable!(),
    }
}

impl InitFlags {
    fn options(self, nick: String, name: String, image: Option<String>) -> init::Options {
        init::Options {
            nick,
            name,
            week: self.week,
            artifact_root: self.artifact_root,
            image,
            skip_setup: self.skip_setup,
            keep_infx: self.keep_infx,
            force: false,
        }
    }
}

fn host_cmd(state: &State, cmd: HostCmd) -> Result<()> {
    let mut hosts = state.load_hosts()?;
    match cmd {
        HostCmd::Ls => {
            print!("{}", state::format_hosts(&hosts));
        }
        HostCmd::Add {
            nick,
            home,
            model,
            sock,
            rest,
            force,
        } => {
            let host = Host {
                nick,
                model_path: model,
                docker_sock: sock,
                host_home: home,
                rest,
            };
            host.validate()?;
            match hosts.iter().position(|h| h.nick == host.nick) {
                Some(_) if !force => bail!("host '{}' already exists; use --force to replace it", host.nick),
                Some(i) => hosts[i] = host,
                None => hosts.push(host),
            }
            state.save_hosts(&hosts)?;
        }
        HostCmd::Rm { nick } => {
            let before = hosts.len();
            hosts.retain(|h| h.nick != nick);
            if hosts.len() == before {
                bail!("host '{nick}' not found");
            }
            state.save_hosts(&hosts)?;
        }
    }
    Ok(())
}

fn config_cmd(state: &mut State, cmd: ConfigCmd) -> Result<()> {
    match cmd {
        ConfigCmd::Ls => {
            println!("# config root {} ({})", state.root.display(), state.from);
            println!(
                "# work year {} / week {} (ISO, from today)",
                state::work_year(),
                state::work_week()
            );
            let (root, from) = state::artifact_root()?;
            println!("# artifact root {root} ({from})");
            let (repo, from) = state::repo_root()?;
            println!("# repo {repo} ({from})");
            for (key, _, desc) in state::KEYS {
                let v = state.get(key)?;
                let origin = if state.is_explicit(key) { "" } else { "  (default)" };
                println!("# {desc}");
                println!("{key} = {}{origin}", v.as_deref().unwrap_or("<unset>"));
            }
        }
        ConfigCmd::Get { key } => println!("{}", state.require(&key)?),
        ConfigCmd::Set { key, value } => state.set(&key, Some(&value))?,
        ConfigCmd::Unset { key } => state.set(&key, None)?,
    }
    Ok(())
}
