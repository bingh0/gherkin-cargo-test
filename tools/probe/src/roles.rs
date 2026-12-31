//! What the probe does as a child process of itself.

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{exit, Command, Stdio};
use std::time::Duration;

/// Longer than any question waits; a forgotten child ends by itself.
const FORGOTTEN: Duration = Duration::from_secs(20);

/// This binary in a role.
pub fn play_as(role: &str) -> Command {
    play_by(
        &std::env::current_exe().expect("the probe's own path"),
        role,
    )
}

pub fn play_by(exe: &Path, role: &str) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(["--as", role]).stdin(Stdio::null());
    cmd
}

fn ready() {
    println!("ready");
    let _ = std::io::stdout().flush();
}

fn wait() -> ! {
    std::thread::sleep(FORGOTTEN);
    exit(99)
}

/// Play the role and end the process.
pub fn play(args: &[OsString]) -> ! {
    let role = args[0].to_string_lossy().into_owned();
    let path = args.get(1).map(Path::new);
    let path = || path.expect("a path");
    match role.as_str() {
        "exit" => {
            let code = args[1].to_string_lossy();
            exit(code.parse().expect("a code"))
        }
        "panic" => panic!("the probe's child panics, as asked"),
        "abort" => std::process::abort(),
        "wait" => {
            ready();
            wait()
        }
        // A thread ends the process while `main` waits.
        "exit-from-thread" => {
            std::thread::spawn(|| exit(0));
            wait()
        }
        // Two threads end it at one moment, with two codes.
        "exit-from-two" => {
            let meet = std::sync::Arc::new(std::sync::Barrier::new(2));
            let other = meet.clone();
            std::thread::spawn(move || {
                other.wait();
                exit(0)
            });
            meet.wait();
            exit(3)
        }
        "names" => {
            for (name, _) in std::env::vars_os() {
                println!("{name:?}");
            }
        }
        "values" => {
            for (name, value) in std::env::vars_os() {
                if name.to_ascii_lowercase() == OsStr::new("gct_probe_case") {
                    println!("{name:?}={value:?}");
                }
            }
        }
        "arguments" => {
            for arg in &args[1..] {
                println!("{arg:?}");
            }
        }
        "cwd" => println!(
            "{}",
            std::env::current_dir().expect("a working folder").display()
        ),
        "exe" => println!("{}", std::env::current_exe().expect("own path").display()),
        "exe-twice" => {
            println!("{}", std::env::current_exe().expect("own path").display());
            let out = play_as("exe").output().expect("start the copy");
            println!("{}", String::from_utf8_lossy(&out.stdout).trim());
        }
        "open" => match fs::File::open(path()) {
            Ok(_) => println!("ok"),
            Err(e) => println!("{}", crate::word(&e)),
        },
        // Hold a file open until the parent closes this one's input.
        "hold" => {
            let file = fs::File::open(path()).expect("open the file");
            ready();
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
            drop(file);
        }
        // Append two lines, say so, and wait to be killed.
        "append" => {
            let mut file = OpenOptions::new()
                .append(true)
                .open(path())
                .expect("open the file");
            file.write_all(b"one\n").expect("append");
            file.write_all(b"two\n").expect("append");
            ready();
            wait()
        }
        // Start a child that writes the file a moment later, and wait.
        "parent" => {
            let mut child = play_as("write-later")
                .arg(path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("start the grandchild");
            ready();
            let _ = child.wait();
            wait()
        }
        "write-later" => {
            std::thread::sleep(Duration::from_millis(700));
            fs::write(path(), "x").expect("write");
        }
        // Fill standard output, which nobody reads, and count the bytes.
        "fill" => {
            let mut count = fs::File::create(path()).expect("make the count file");
            let mut out = std::io::stdout();
            loop {
                out.write_all(&[b'.'; 1023]).expect("write");
                out.write_all(b"\n").expect("write");
                out.flush().expect("write");
                count.write_all(b".").expect("count");
            }
        }
        other => panic!("no role {other}"),
    }
    exit(0)
}
