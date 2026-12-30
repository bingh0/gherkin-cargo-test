// What a failing proof shows, so that nobody has to run it a second time: every
// child process the case ran (its command, arguments, working folder and set
// variables, the exit status as the system gave it, both output streams whole)
// and the case's folder with the size of every file. Shared by every proof that
// runs a child process; it observes and decides nothing.
//
// `Command` and `Child` stand in for std's of the same names and remember what
// they ran. `folder` names a case's folder. The memory is the thread's own, as
// a case runs on one thread. A proof whose cases panic calls `on_panic` once in
// `main`; a proof that collects its failures adds `tell()` to each.
//
// `GCT_TEST_KEEP` (read here and nowhere else; no code of the crate knows it):
// a folder that receives a copy of a failing case's folder, with the text of
// the failure beside it. CI sets it and uploads what it finds there.

// Each proof uses a part of it.
#![allow(dead_code)]

use std::cell::RefCell;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const KEEP_VAR: &str = "GCT_TEST_KEEP";

/// The latest runs, shown whole. The earlier runs of the same folder, and the
/// runs whose end nobody read, get one line each.
const SHOWN_WHOLE: usize = 3;
/// A larger file is listed and not copied: a proof copies its own binary.
const LARGEST_COPIED: u64 = 1024 * 1024;
const MOST_LISTED: usize = 400;

struct Run {
    number: u64,
    /// The command's file name and its arguments.
    brief: String,
    /// The command, its arguments, folder and variables, one on each line.
    what: String,
    status: Option<ExitStatus>,
    /// None where the streams went elsewhere or were not read here.
    streams: Option<(Vec<u8>, Vec<u8>)>,
}

/// A case's folder and the runs in it. The case of the latest run is the last
/// of the thread's list.
struct Case {
    folder: Option<PathBuf>,
    runs: Vec<Run>,
    /// The latest run when the case was last told.
    told: u64,
}

thread_local! {
    static CASES: RefCell<Vec<Case>> = const { RefCell::new(Vec::new()) };
}

/// The thread's cases, or None when the panic being told came from in here.
fn with_cases<T>(f: impl FnOnce(&mut Vec<Case>) -> T) -> Option<T> {
    CASES
        .try_with(|cases| cases.try_borrow_mut().ok().map(|mut c| f(&mut c)))
        .ok()
        .flatten()
}

/// A new case: what the thread ran before is no longer of interest.
pub fn begin() {
    with_cases(Vec::clear);
}

/// A folder of the case that runs on this thread.
pub fn folder(path: &Path) {
    with_cases(|cases| {
        cases.retain(|c| c.folder.as_deref() != Some(path));
        cases.push(Case {
            folder: Some(path.to_path_buf()),
            runs: Vec::new(),
            told: 0,
        });
    });
}

/// The folder's case is over.
pub fn gone(path: &Path) {
    with_cases(|cases| cases.retain(|c| c.folder.as_deref() != Some(path)));
}

/// A case's folder that lives as long as what was read from it: removed, and
/// its case over, when this is dropped.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(path: PathBuf) -> Folder {
        folder(&path);
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        gone(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

// --- std's Command and Child, remembered ----------------------------------------

pub struct Command(std::process::Command);

impl Command {
    pub fn new(program: impl AsRef<OsStr>) -> Command {
        Command(std::process::Command::new(program))
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Command {
        self.0.arg(arg);
        self
    }

    pub fn args<S: AsRef<OsStr>>(&mut self, args: impl IntoIterator<Item = S>) -> &mut Command {
        self.0.args(args);
        self
    }

    pub fn env(&mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Command {
        self.0.env(name, value);
        self
    }

    pub fn envs<K: AsRef<OsStr>, V: AsRef<OsStr>>(
        &mut self,
        all: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Command {
        self.0.envs(all);
        self
    }

    pub fn env_remove(&mut self, name: impl AsRef<OsStr>) -> &mut Command {
        self.0.env_remove(name);
        self
    }

    pub fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Command {
        self.0.current_dir(dir);
        self
    }

    pub fn stdin(&mut self, to: impl Into<Stdio>) -> &mut Command {
        self.0.stdin(to);
        self
    }

    pub fn stdout(&mut self, to: impl Into<Stdio>) -> &mut Command {
        self.0.stdout(to);
        self
    }

    pub fn stderr(&mut self, to: impl Into<Stdio>) -> &mut Command {
        self.0.stderr(to);
        self
    }

    #[cfg(unix)]
    pub fn process_group(&mut self, group: i32) -> &mut Command {
        std::os::unix::process::CommandExt::process_group(&mut self.0, group);
        self
    }

    pub fn output(&mut self) -> io::Result<Output> {
        let number = self.starts();
        let out = self.0.output();
        ended(number, |run| match &out {
            Ok(out) => {
                run.status = Some(out.status);
                run.streams = Some((out.stdout.clone(), out.stderr.clone()));
            }
            Err(e) => run.what.push_str(&format!("  NOT STARTED: {e:?}\n")),
        });
        out
    }

    pub fn status(&mut self) -> io::Result<ExitStatus> {
        let number = self.starts();
        let status = self.0.status();
        ended(number, |run| match &status {
            Ok(status) => run.status = Some(*status),
            Err(e) => run.what.push_str(&format!("  NOT STARTED: {e:?}\n")),
        });
        status
    }

    pub fn spawn(&mut self) -> io::Result<Child> {
        let number = self.starts();
        match self.0.spawn() {
            Ok(child) => {
                let id = child.id();
                ended(number, |run| {
                    run.what.push_str(&format!("  process id: {id}\n"));
                });
                Ok(Child { child, number })
            }
            Err(e) => {
                ended(number, |run| {
                    run.what.push_str(&format!("  NOT STARTED: {e:?}\n"));
                });
                Err(e)
            }
        }
    }

    /// Remember the run, under the case whose folder it names (as its working
    /// folder or in a variable), else under the case that began last.
    fn starts(&self) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let cwd = self.0.get_current_dir();
        let vars: Vec<(String, String)> = self
            .0
            .get_envs()
            .filter_map(|(k, v)| Some((k, v?)))
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )
            })
            .collect();
        let args: Vec<_> = self.0.get_args().collect();
        let own = std::env::current_dir();
        let mut what = format!(
            "  command: {:?}\n  arguments: {args:?}\n",
            self.0.get_program()
        );
        what.push_str(&match (cwd, &own) {
            (Some(dir), _) => format!("  working folder: {}\n", dir.display()),
            (None, Ok(dir)) => format!("  working folder: {} (this test's own)\n", dir.display()),
            (None, Err(e)) => format!("  working folder: unknown ({e})\n"),
        });
        for (name, value) in &vars {
            what.push_str(&format!("  variable set: {name}={value:?}\n"));
        }
        let program = Path::new(self.0.get_program());
        let program = program.file_name().unwrap_or(program.as_os_str());
        let run = Run {
            number,
            brief: format!("{} {args:?}", program.to_string_lossy()),
            what,
            status: None,
            streams: None,
        };
        with_cases(|cases| {
            let named = |c: &Case| {
                c.folder.as_ref().is_some_and(|f| {
                    let text = f.to_string_lossy();
                    cwd.is_some_and(|d| d.starts_with(f))
                        || vars.iter().any(|(_, v)| v.contains(text.as_ref()))
                })
            };
            let mut case = match cases.iter().rposition(named) {
                Some(at) => cases.remove(at),
                None => cases.pop().unwrap_or(Case {
                    folder: None,
                    runs: Vec::new(),
                    told: 0,
                }),
            };
            case.runs.push(run);
            cases.push(case);
        });
        number
    }
}

/// What became of a run. A run that ended is the latest of its case, and its
/// case the latest of the thread: of several runs at once, the one just read
/// is the one a failure is about.
fn ended(number: u64, how: impl FnOnce(&mut Run)) {
    with_cases(|cases| {
        let found = cases.iter().enumerate().find_map(|(c, case)| {
            let r = case.runs.iter().position(|r| r.number == number)?;
            Some((c, r))
        });
        let Some((c, r)) = found else { return };
        how(&mut cases[c].runs[r]);
        if cases[c].runs[r].status.is_some() {
            let mut case = cases.remove(c);
            let run = case.runs.remove(r);
            case.runs.push(run);
            cases.push(case);
        }
    });
}

pub struct Child {
    child: std::process::Child,
    number: u64,
}

impl Child {
    pub fn wait_with_output(self) -> io::Result<Output> {
        let out = self.child.wait_with_output();
        if let Ok(out) = &out {
            ended(self.number, |run| {
                run.status = Some(out.status);
                run.streams = Some((out.stdout.clone(), out.stderr.clone()));
            });
        }
        out
    }

    /// Wait for the end of a run whose standard output nobody reads until
    /// then. Its standard error is read all along: a run that says more there
    /// than a pipe holds would otherwise never end.
    pub fn wait_then_read(self) -> io::Result<Output> {
        self.wait_then_read_within(UNREAD_LIMIT)
    }

    /// The same under a limit of the caller's. Neither the child nor its
    /// output is waited for without one: a process of the child's own can hold
    /// both pipes after the child is gone, so a reader that is still blocked
    /// is left behind and never joined. Past the limit this panics with what
    /// had arrived on both streams.
    pub fn wait_then_read_within(mut self, limit: Duration) -> io::Result<Output> {
        // As `Child::wait` does.
        drop(self.child.stdin.take());
        let errors = Reading::of(self.child.stderr.take().expect("a piped standard error"));
        let deadline = Instant::now() + limit;
        let mut status = exit_until(&mut self.child, deadline)?;
        let output = self.child.stdout.take().expect("a piped standard output");
        let output = Reading::of(output);
        // A child that ended near the limit still has its output to be read.
        let read_by = deadline.max(Instant::now() + AFTER_KILL);
        let whole = status.is_some() && Reading::all_end(&[&output, &errors], read_by);
        if !whole {
            // A child that has ended already cannot be killed: not a fault.
            let _ = self.child.kill();
            let by = Instant::now() + AFTER_KILL;
            status = exit_until(&mut self.child, by)?;
            Reading::all_end(&[&output, &errors], by);
        }
        let (stdout, stderr) = (output.arrived()?, errors.arrived()?);
        ended(self.number, |run| {
            run.status = status;
            run.streams = Some((stdout.clone(), stderr.clone()));
        });
        match status {
            Some(status) if whole => Ok(Output {
                status,
                stdout,
                stderr,
            }),
            _ => panic!(
                "the run did not end within {limit:?}: its process or a pipe of its output was \
                 still open. The child: {}.\nstandard output:\n{}\nstandard error:\n{}",
                status.map_or("killed, and it has not ended".to_string(), |s| s
                    .to_string()),
                without_fill(&stdout),
                without_fill(&stderr)
            ),
        }
    }
}

/// How long `wait_then_read` waits for a run and for its output.
const UNREAD_LIMIT: Duration = Duration::from_secs(60);
/// How long past the limit for what has arrived on both streams.
const AFTER_KILL: Duration = Duration::from_secs(3);

/// The child's exit status, or None where it has not ended by `deadline`.
fn exit_until(
    child: &mut std::process::Child,
    deadline: Instant,
) -> io::Result<Option<ExitStatus>> {
    loop {
        let status = child.try_wait()?;
        if status.is_some() || Instant::now() >= deadline {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A pipe being read to its end by a thread of its own; what has arrived can
/// be taken while the thread is still reading.
struct Reading {
    bytes: Arc<Mutex<Vec<u8>>>,
    thread: JoinHandle<io::Result<()>>,
}

impl Reading {
    fn of(mut pipe: impl Read + Send + 'static) -> Reading {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&bytes);
        let thread = std::thread::spawn(move || {
            let mut chunk = [0; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => return Ok(()),
                    Ok(n) => into
                        .lock()
                        .expect("the bytes read")
                        .extend_from_slice(&chunk[..n]),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
        });
        Reading { bytes, thread }
    }

    /// Whether every pipe was read to its end by `deadline`.
    fn all_end(all: &[&Reading], deadline: Instant) -> bool {
        loop {
            if all.iter().all(|r| r.thread.is_finished()) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// What has arrived. A thread that is still reading is left behind.
    fn arrived(self) -> io::Result<Vec<u8>> {
        if self.thread.is_finished() {
            self.thread.join().expect("a reader of the output")?;
        }
        let mut bytes = self.bytes.lock().expect("the bytes read");
        Ok(std::mem::take(&mut *bytes))
    }
}

/// The text with each long run of `.`, the fill of a pipe, told by its length.
fn without_fill(bytes: &[u8]) -> String {
    const SHORTEST: usize = 40;
    let text = String::from_utf8_lossy(bytes);
    let mut short = String::new();
    let mut rest: &str = &text;
    while let Some(at) = rest.find('.') {
        let (before, dots) = rest.split_at(at);
        let n = dots.len() - dots.trim_start_matches('.').len();
        short.push_str(before);
        if n < SHORTEST {
            short.push_str(&dots[..n]);
        } else {
            short.push_str(&format!("[{n} '.' of fill]"));
        }
        rest = &dots[n..];
    }
    short.push_str(rest);
    short
}

impl Deref for Child {
    type Target = std::process::Child;
    fn deref(&self) -> &std::process::Child {
        &self.child
    }
}

impl DerefMut for Child {
    fn deref_mut(&mut self) -> &mut std::process::Child {
        &mut self.child
    }
}

/// The standard error on record for the thread's latest run: what a failure
/// told now would be about.
pub fn latest_errors() -> Option<String> {
    with_cases(|cases| {
        let (_, errors) = cases.last()?.runs.last()?.streams.as_ref()?;
        Some(String::from_utf8_lossy(errors).into_owned())
    })
    .flatten()
}

// --- The telling ------------------------------------------------------------------

/// Tell every panic of a case, after the message of the panic itself. The text
/// is printed with one call, so that cases that fail at once stay apart.
pub fn on_panic() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let text = told(&info.to_string());
        if !text.is_empty() {
            eprint!("{text}");
        }
    }));
}

/// What the case on this thread ran, for the message of its failure. Empty
/// when it ran nothing.
pub fn tell() -> String {
    told("")
}

/// Nothing in here may panic: it runs inside the panic hook.
fn told(why: &str) -> String {
    with_cases(|cases| {
        cases.retain(|c| c.folder.is_some() || !c.runs.is_empty());
        let mut text = String::new();
        let Some((last, others)) = cases.split_last_mut() else {
            return text;
        };
        if last.runs.is_empty() && others.iter().all(|c| c.runs.is_empty()) {
            return text;
        }
        text.push_str("\n==== EVIDENCE: what the failing case ran ====\n");
        if !why.is_empty() {
            text.push_str(&format!("the failure: {why}\n"));
        }
        for other in others.iter().filter(|c| !c.runs.is_empty()) {
            text.push_str(&format!(
                "beside it, in {}:\n",
                other.folder.as_ref().map_or_else(
                    || "no folder of its own".to_string(),
                    |f| f.display().to_string()
                )
            ));
            for run in &other.runs {
                text.push_str(&short(run));
            }
        }
        let latest = last.runs.last().map_or(0, |r| r.number);
        if latest > 0 && last.told == latest {
            text.push_str("the runs and the folder are those of the failure told before this\n");
        } else {
            let first_whole = last.runs.len().saturating_sub(SHOWN_WHOLE);
            for (i, run) in last.runs.iter().enumerate() {
                if i < first_whole || (run.status.is_none() && run.number != latest) {
                    text.push_str(&short(run));
                } else {
                    text.push_str(&format!("run {} of {}\n", i + 1, last.runs.len()));
                    text.push_str(&whole(run));
                }
            }
            if let Some(folder) = &last.folder {
                text.push_str(&listing(folder));
            }
        }
        last.told = latest;
        if let Some(folder) = last.folder.clone() {
            text.push_str(&keep(&folder, &text));
        }
        text.push_str("==== end of the evidence ====\n");
        text
    })
    .unwrap_or_default()
}

fn status_text(run: &Run) -> String {
    match run.status {
        // A Windows code such as 0xC0000409 is known by its hexadecimal form.
        Some(status) => match status.code() {
            Some(code) => format!("{status} (code {code}, 0x{code:X})"),
            None => format!("{status} (no code: {status:?})"),
        },
        None => "its end was not read here".to_string(),
    }
}

fn short(run: &Run) -> String {
    format!("  another run: {}: {}\n", run.brief, status_text(run))
}

fn whole(run: &Run) -> String {
    let mut text = format!("{}  exit status: {}\n", run.what, status_text(run));
    let Some((out, err)) = &run.streams else {
        text.push_str("  its output streams were not read here\n");
        return text;
    };
    for (name, bytes) in [("stdout", out), ("stderr", err)] {
        let body = String::from_utf8_lossy(bytes);
        text.push_str(&format!("  {name}, {} bytes:\n{body}", bytes.len()));
        if !body.is_empty() && !body.ends_with('\n') {
            text.push('\n');
        }
    }
    text
}

/// The files under a folder, links as links: the path, and what it is.
fn walk(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            out.push((dir.to_path_buf(), format!("cannot be listed: {e:?}")));
            return;
        }
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => {
                let to = fs::read_link(&path);
                out.push((path, format!("link to {to:?}")));
            }
            Ok(m) if m.is_dir() => {
                out.push((path.clone(), "folder".to_string()));
                walk(&path, out);
            }
            Ok(m) => out.push((path, format!("{} bytes", m.len()))),
            Err(e) => out.push((path, format!("cannot be read: {e:?}"))),
        }
    }
}

fn listing(folder: &Path) -> String {
    let mut text = format!("the case's folder {}:\n", folder.display());
    if !folder.exists() {
        text.push_str("  is not there any more\n");
        return text;
    }
    let mut files = Vec::new();
    walk(folder, &mut files);
    for (path, what) in files.iter().take(MOST_LISTED) {
        let name = path.strip_prefix(folder).unwrap_or(path);
        text.push_str(&format!("  {} : {what}\n", name.display()));
    }
    if files.len() > MOST_LISTED {
        text.push_str(&format!("  and {} more\n", files.len() - MOST_LISTED));
    }
    text
}

/// Copy the case's folder to the folder of `GCT_TEST_KEEP`, with `text` beside
/// it, and say where it is.
fn keep(folder: &Path, text: &str) -> String {
    let Some(to) = std::env::var_os(KEEP_VAR).filter(|v| !v.is_empty()) else {
        return format!("set {KEEP_VAR} to a folder to keep a copy of the case's folder\n");
    };
    let target = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    // Cargo's hash after the name of the target says nothing.
    let target = target.rsplit_once('-').map_or(target.as_str(), |(t, _)| t);
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kept = PathBuf::from(to).join(format!("{target}--{}", safe(&name)));
    let copied = fs::create_dir_all(&kept)
        .and_then(|()| {
            // One case can fail more than once: each text is kept.
            use std::io::Write;
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(kept.join("evidence.txt"))?;
            file.write_all(text.as_bytes())
        })
        .and_then(|()| copy(folder, &kept.join("folder")));
    match copied {
        Ok(()) => format!("kept: {}\n", kept.display()),
        Err(e) => format!("NOT KEPT (whole) in {}: {e:?}\n", kept.display()),
    }
}

/// A file name that an upload of artifacts takes on every system.
fn safe(name: &str) -> String {
    name.replace(['"', ':', '<', '>', '|', '*', '?', '\r', '\n', '\\'], "_")
}

/// The files of a folder, without the links and the large files, which the
/// listing names. A file that cannot be read is named in one beside it.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    walk(from, &mut files);
    fs::create_dir_all(to)?;
    for (path, what) in files {
        let Ok(name) = path.strip_prefix(from) else {
            continue;
        };
        let mut place = to.to_path_buf();
        for part in name.components() {
            place.push(safe(&part.as_os_str().to_string_lossy()));
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            fs::create_dir_all(&place)?;
            continue;
        }
        let read = if meta.is_file() && meta.len() <= LARGEST_COPIED {
            fs::read(&path)
        } else {
            Err(io::Error::other("left out"))
        };
        match read {
            Ok(bytes) => fs::write(&place, bytes)?,
            Err(e) => {
                let mut note = place.into_os_string();
                note.push(".not-copied.txt");
                fs::write(PathBuf::from(note), format!("{what}: {e}\n"))?;
            }
        }
    }
    Ok(())
}
