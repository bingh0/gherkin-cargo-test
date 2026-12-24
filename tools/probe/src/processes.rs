//! Processes: how they end, what they inherit, how long they take.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::roles::{play_as, play_by};
use crate::{word, Ask};

fn how(status: ExitStatus) -> String {
    #[cfg(unix)]
    let signal = format!(
        "{:?}",
        std::os::unix::process::ExitStatusExt::signal(&status)
    );
    #[cfg(not(unix))]
    let signal = "none on this system";
    let hex = status.code().map_or(String::new(), |c| format!(" 0x{c:X}"));
    format!("code {:?}{hex}; signal {signal}; {status}", status.code())
}

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdout(Stdio::null()).stderr(Stdio::null())
}

/// A child that said it is ready.
fn ready(cmd: &mut Command) -> std::io::Result<Child> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    child
        .stdout
        .as_mut()
        .expect("piped")
        .read_exact(&mut [0; 5])?;
    Ok(child)
}

pub fn processes(ask: &Ask) {
    ask.part(endings);
    ask.part(stopped_from_outside);
    ask.part(what_outlives);
    ask.part(environment);
    ask.part(timing);
    ask.part(own_binary);
}

fn endings(ask: &Ask) {
    for code in ["0", "3", "101", "256", "-1"] {
        ask.told_as(
            &format!("exit-{code}"),
            &format!("what a parent reads after exit({code})"),
            &quiet(play_as("exit").arg(code)).status(),
            |s| how(*s),
        );
    }
    for (role, question) in [
        ("panic", "after a panic of the main thread"),
        ("abort", "after an abort"),
    ] {
        ask.told_as(role, question, &quiet(&mut play_as(role)).status(), |s| {
            how(*s)
        });
    }
    for (role, question) in [
        (
            "exit-from-thread",
            "a thread calls exit(0) while main waits, 20 times: the codes",
        ),
        (
            "exit-from-two",
            "two threads call exit(0) and exit(3) at once, 20 times: the codes",
        ),
    ] {
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..20 {
            seen.push(match quiet(&mut play_as(role)).status() {
                Ok(status) => match status.code() {
                    Some(code) => code.to_string(),
                    None => status.to_string(),
                },
                Err(e) => word(&e),
            });
        }
        seen.sort();
        let mut counts: Vec<(String, usize)> = Vec::new();
        for one in seen {
            match counts.last_mut() {
                Some((same, n)) if *same == one => *n += 1,
                _ => counts.push((one, 1)),
            }
        }
        let counts: Vec<String> = counts.iter().map(|(c, n)| format!("{n} x {c}")).collect();
        ask.say(role, question, counts.join(", "));
    }
}

fn stopped_from_outside(ask: &Ask) {
    let question = "a child killed by its parent (Child::kill)";
    let killed = ready(&mut play_as("wait")).and_then(|mut child| {
        child.kill()?;
        child.wait()
    });
    ask.told_as("killed", question, &killed, |s| how(*s));
    let tools: [(&str, &str, &str, &[&str]); 3] = [
        (
            "terminated",
            "a child sent a terminate (kill -s TERM)",
            "kill",
            &["-s", "TERM"],
        ),
        (
            "interrupted",
            "a child sent an interrupt (kill -s INT)",
            "kill",
            &["-s", "INT"],
        ),
        (
            "taskkill",
            "a child stopped by taskkill /F /PID",
            "taskkill",
            &["/F", "/PID"],
        ),
    ];
    for (id, question, tool, args) in tools {
        if (tool == "taskkill") != cfg!(windows) {
            ask.not_asked(
                id,
                question,
                "this system has no such way to stop a process",
            );
            continue;
        }
        let ended = ready(&mut play_as("wait")).and_then(|mut child| {
            let done = quiet(Command::new(tool).args(args).arg(child.id().to_string())).status();
            if !done.as_ref().is_ok_and(|s| s.success()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::other(format!("{tool} gave {done:?}")));
            }
            child.wait()
        });
        ask.told_as(id, question, &ended, |s| how(*s));
    }
}

fn what_outlives(ask: &Ask) {
    let dir = ask.folder("outlives");
    let file = dir.join("reports");
    fs::write(&file, "").expect("make the reports");
    let text = ready(play_as("append").arg(&file)).and_then(|mut child| {
        child.kill()?;
        child.wait()?;
        fs::read_to_string(&file)
    });
    ask.told_as(
        "killed-writer",
        "a child appends two lines and is killed: what the parent reads",
        &text,
        |t| format!("{t:?}"),
    );
    let late = dir.join("late");
    let killed = ready(play_as("parent").arg(&late)).and_then(|mut child| {
        child.kill()?;
        child.wait()
    });
    std::thread::sleep(Duration::from_millis(2500));
    ask.told_as(
        "orphan",
        "a process is killed while its own child works: does that child go on",
        &killed,
        |_| late.exists().to_string(),
    );
    let count = dir.join("count");
    let filled = play_as("fill")
        .arg(&count)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .and_then(|mut child| {
            std::thread::sleep(Duration::from_millis(1000));
            child.kill()?;
            child.wait()?;
            Ok(fs::metadata(&count)?.len())
        });
    ask.told_as(
        "pipe",
        "how much a child writes into a pipe nobody reads before it waits",
        &filled,
        |n| format!("{} bytes, in writes of 1024", n * 1024),
    );
}

fn lines(out: &std::process::Output) -> Vec<String> {
    let mut lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    lines.sort();
    lines
}

fn environment(ask: &Ask) {
    let out = play_as("values")
        .env("GCT_PROBE_CASE", "capitals")
        .env("Gct_Probe_Case", "mixed")
        .output();
    ask.told_as(
        "variable-case",
        "a variable set as GCT_PROBE_CASE and as Gct_Probe_Case: what the child has",
        &out,
        |out| lines(out).join(", "),
    );
    // The run's file is addressed by a digest of these names (`identity` in
    // src/supervise.rs), so the copy must have those of its supervisor.
    let mut own: Vec<String> = std::env::vars_os().map(|(n, _)| format!("{n:?}")).collect();
    own.sort();
    let odd: Vec<&String> = own.iter().filter(|n| n.starts_with("\"=")).collect();
    ask.say(
        "variable-names.odd",
        "names of this process's variables that begin with = (Windows keeps folders in such)",
        format!("{odd:?}"),
    );
    let same = |id: &str, question: &str, cmd: &mut Command| {
        ask.told_as(
            id,
            question,
            &cmd.env("GCT_PROBE_ONE", "1").output(),
            |out| {
                let theirs: Vec<String> = lines(out)
                    .into_iter()
                    .filter(|n| n != "\"GCT_PROBE_ONE\"")
                    .collect();
                let more: Vec<_> = theirs.iter().filter(|n| !own.contains(n)).collect();
                let fewer: Vec<_> = own.iter().filter(|n| !theirs.contains(n)).collect();
                if more.is_empty() && fewer.is_empty() && own.len() == theirs.len() {
                    format!("the same {} names", own.len())
                } else {
                    format!("ANOTHER SET: more {more:?}, fewer {fewer:?}")
                }
            },
        );
    };
    same(
        "variable-names",
        "a child started with one variable more: are the names of the others the same",
        &mut play_as("names"),
    );
    let given = [
        "",
        "two words",
        "a\"quote",
        "back\\",
        "*",
        "é😀",
        "--x=a b\\\"",
    ];
    ask.told_as(
        "arguments",
        "do arguments reach a child as they were given (empty, spaces, quotes, a last backslash, *)",
        &play_as("arguments").args(given).output(),
        |out| {
            let mut wanted: Vec<String> = given.iter().map(|a| format!("{a:?}")).collect();
            wanted.sort();
            let got = lines(out);
            if got == wanted {
                "as given".to_string()
            } else {
                format!("CHANGED: {got:?}")
            }
        },
    );
}

fn start(exe: &Path) -> std::io::Result<Duration> {
    let began = Instant::now();
    quiet(play_by(exe, "exit").arg("0")).status()?;
    Ok(began.elapsed())
}

fn timing(ask: &Ask) {
    let exe = std::env::current_exe().expect("own path");
    let mut took: Vec<Duration> = (0..20).filter_map(|_| start(&exe).ok()).collect();
    took.sort();
    ask.say(
        "start-time",
        "how long starting this binary again takes, to its end (20 times)",
        match took.as_slice() {
            [] => "it could not be started".to_string(),
            all => format!(
                "median {:?}, shortest {:?}, longest {:?}",
                all[all.len() / 2],
                all[0],
                all[all.len() - 1]
            ),
        },
    );
}

/// The proofs copy the test binary and start the copy; one removes it.
fn own_binary(ask: &Ask) {
    let exe = std::env::current_exe().expect("own path");
    let dir = ask.folder("binary");
    let name = |n: &str| dir.join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
    let fresh = name("fresh");
    let twice = fs::copy(&exe, &fresh).and_then(|_| Ok((start(&fresh)?, start(&fresh)?)));
    ask.told_as(
        "start-fresh-copy",
        "a binary just copied: how long its first start takes, and its second",
        &twice,
        |(first, second)| format!("{first:?}, then {second:?}"),
    );
    // Six threads copy and start at once: a child that another thread starts
    // can hold the copy's write handle for a moment.
    let errors: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = (0..6)
            .map(|t| {
                let (exe, name) = (&exe, &name);
                s.spawn(move || {
                    let mut errors = Vec::new();
                    for i in 0..10 {
                        let own = name(&format!("own-{t}-{i}"));
                        let ran = fs::copy(exe, &own).and_then(|_| start(&own));
                        if let Err(e) = ran {
                            errors.push(word(&e));
                        }
                        let _ = fs::remove_file(&own);
                    }
                    errors
                })
            })
            .collect();
        all.into_iter()
            .flat_map(|t| t.join().unwrap_or_default())
            .collect()
    });
    ask.say(
        "start-fresh-copy.at-once",
        "six threads each copy the binary and start the copy, 10 times: the errors",
        format!("{} of 60: {errors:?}", errors.len()),
    );
    let running = name("running");
    if fs::copy(&exe, &running).is_err() {
        return;
    }
    match ready(&mut play_by(&running, "wait")) {
        Err(e) => ask.told(
            "running-binary",
            "start the copied binary",
            &Err::<(), _>(e),
        ),
        Ok(mut child) => {
            ask.told(
                "running-binary.rename",
                "rename a binary that is running",
                &fs::rename(&running, name("renamed")),
            );
            let now = if running.exists() {
                running
            } else {
                name("renamed")
            };
            ask.told(
                "running-binary.remove",
                "remove a binary that is running",
                &fs::remove_file(now),
            );
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    let folder = dir.join("cwd");
    fs::create_dir_all(&folder).expect("make a folder");
    if let Ok(mut child) = ready(play_as("wait").current_dir(&folder)) {
        ask.told(
            "remove-cwd",
            "remove a folder that is a running child's working folder",
            &fs::remove_dir(&folder),
        );
        let _ = child.kill();
        let _ = child.wait();
    }
}
