//! What the system is, and what the checkout did to the repository's files.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::Ask;

/// What a command prints, on one line; or why it gave nothing.
pub fn said(program: &str, args: &[&str], dir: Option<&Path>) -> String {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    match cmd.output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let err = String::from_utf8_lossy(&out.stderr);
            let all: Vec<&str> = text
                .lines()
                .chain(err.lines())
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            let text = all.join("; ");
            if out.status.success() {
                text
            } else {
                format!("{} ended with {}: {text}", program, out.status)
            }
        }
        Err(e) => format!("{program} cannot be started: {e}"),
    }
}

pub fn system(ask: &Ask) {
    let version = if cfg!(windows) {
        said("cmd", &["/d", "/c", "ver"], None)
    } else if cfg!(target_os = "macos") {
        said("sw_vers", &[], None)
    } else {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "no /etc/os-release".to_string())
    };
    ask.say("version", "the system's name and version", version);
    if cfg!(unix) {
        ask.say("kernel", "the kernel", said("uname", &["-srm"], None));
    } else {
        ask.not_asked("kernel", "the kernel", "no uname on this system");
    }
    ask.say(
        "target",
        "what the probe was built for",
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    );
    ask.told_as(
        "processors",
        "the number of processors a program may use",
        &std::thread::available_parallelism(),
        |n| n.to_string(),
    );
    ask.say("rustc", "the compiler", said("rustc", &["-Vv"], None));
    ask.say("cargo", "cargo", said("cargo", &["-V"], None));
    ask.say("git", "git", said("git", &["--version"], None));
    let started: Vec<String> = [
        ("sh", &["-c", "exit 0"][..]),
        ("kill", &["-l"]),
        ("mkfifo", &["--version"]),
        ("env", &["true"]),
        ("prlimit", &["--version"]),
        ("taskkill", &["/?"]),
    ]
    .iter()
    .map(
        |(program, args)| match Command::new(program).args(*args).output() {
            Ok(_) => format!("{program}: there"),
            Err(e) => format!("{program}: {}", crate::word(&e)),
        },
    )
    .collect();
    ask.say(
        "tools",
        "which programs the proofs start are there",
        started.join(", "),
    );
    let mut slept: Vec<Duration> = (0..50)
        .map(|_| {
            let began = Instant::now();
            std::thread::sleep(Duration::from_millis(5));
            began.elapsed()
        })
        .collect();
    slept.sort();
    ask.say(
        "sleep",
        "how long a sleep of 5 ms takes (50 times)",
        format!("median {:?}, longest {:?}", slept[25], slept[49]),
    );
}

/// The repository this probe was built in.
fn repository() -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    own.ancestors().nth(2).unwrap_or(own).to_path_buf()
}

pub fn checkout(ask: &Ask) {
    let repo = repository();
    let files = [
        "README.md",
        "docs/release-notes-0.13.0.md",
        "src/refusal.rs",
        "scope/0.13/features/how-a-refusal-arrives.feature",
    ];
    for file in files {
        let read = std::fs::read(repo.join(file));
        ask.told_as(
            &format!("line-ends:{file}"),
            "how many of its lines end with CR LF",
            &read,
            |bytes| {
                let lines = bytes.iter().filter(|b| **b == b'\n').count();
                let crlf = bytes.windows(2).filter(|w| w == b"\r\n").count();
                format!("{crlf} of {lines}")
            },
        );
    }
    let mut args = vec!["ls-files", "--eol", "--"];
    args.extend(files);
    ask.say(
        "eol",
        "git's own word on them: in the index, in the working tree, the attribute",
        said("git", &args, Some(&repo)),
    );
    ask.say(
        "autocrlf",
        "git's core.autocrlf, and the file that sets it",
        match said(
            "git",
            &["config", "--show-origin", "--get", "core.autocrlf"],
            Some(&repo),
        ) {
            t if t.contains("ended with") => "not set".to_string(),
            t => t,
        },
    );
}
