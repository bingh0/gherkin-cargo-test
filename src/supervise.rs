//! The supervised copy (D18, D20, D59, D99): how the runner sees a process
//! that something ends early.
//!
//! `Features::run()` never runs a scenario in the process cargo started. That
//! process is the SUPERVISOR: it starts the same test binary again, with the
//! same arguments, environment and standard streams, waits for it, and judges
//! how it ended. The second process is the COPY: it runs the trials as an
//! unsupervised run did and reports each scenario's start and end, and its
//! own end, in the run's file. No switch turns this off. Only `run()` is
//! supervised: the two unsupervised functions (`seam.rs`) leave the trials to
//! the caller's process.
//!
//! The run's file (working assumption 5 of scope/0.13/FIVE-QUESTIONS.md,
//! accepted by the owner and not a ruling): one for each run, in the system's
//! temporary folder, named from the binary and the run id, made by the
//! supervisor and named to the copy in one environment variable (`RUN_VAR`).
//!
//! Its life. The copy takes it: it opens the file and then REMOVES ITS NAME.
//! Both processes keep it open, so it lives as long as either needs it, a kill
//! after that moment leaves nothing behind, and a step that empties the
//! temporary folder does no harm. Removing a name succeeds for one process
//! only, so this is also how a copy knows it is the copy: every process a step
//! starts inherits the variable, finds no file under it, and supervises
//! itself. A copy that never took the file leaves it to the supervisor, which
//! removes it at the end. Only a kill before the copy took it leaves a file;
//! it misleads no later run, which has a file of its own.
//! On Windows too a removed name is gone at once, for a child process as well,
//! while other handles are open (seen in CI, on NTFS). By reading only: on a
//! file system that keeps the name until the last handle is closed, a run
//! started inside a run would be refused ("cannot be taken").
//!
//! A `main` that REMOVES the variable leaves the copy not knowing it is one,
//! and the depth goes with it. So a supervisor first counts the runs that wait
//! for a copy to take their file: files in the temporary folder for the same
//! binary and arguments, whose time is fresh (a waiting supervisor refreshes
//! its own). A chain that nothing recognises adds one at each level, and is
//! refused at `MOST_WAITING`.
//!
//! A process started before the copy reached `Features::run()` (by the code of
//! a test target's `main`) could come first. So the file's first line also
//! says which process it is for: a digest of the binary, the arguments and the
//! names of the environment's variables (and, for the count above, a digest of
//! the binary and the arguments alone). A process id is never used: inside a
//! process namespace two processes can have the same one.
//!
//! The first line ends with four more digests: of the canonical working folder
//! the first process was in at `run()`, and of what it was about to run (the
//! feature files, the manifest's place, the names given). A copy that comes to
//! `run()` in another folder, or with another of those three, runs nothing
//! (`Copy::in_the_first_folder`, `Copy::runs_the_same`). They are words of the
//! file and not a second variable: a variable would change the names the copy
//! is known by, and every process a step starts would inherit it.
//!
//! The lines after the first, each written with a single call, the first three
//! with one call for all:
//!
//! ```text
//! plan <scenarios to run>[ <the path, as shown, of the manifest it owes>]
//! checks <check trials of the runner's own to run>
//! withheld <the path, as shown, of a manifest asked for and withheld>
//! start <number> <Feature> :: <title>
//! passed <number>
//! failed <number>
//! failed-check <the check's name>
//! check-ended
//! refused
//! second-run <the line>
//! manifest <length of the path> <length of the text>
//! <the real path><the manifest's text>
//! finished <exit code>
//! ```

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::process::{exit, Command, ExitStatus};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread::ThreadId;
use std::time::{Duration, SystemTime};

use crate::placing::{self, Fault};
use crate::refusal::{self, Place, RefusalName};

/// The variable that names the run's file to the copy: `<depth>:<path>`. Every
/// process a step starts inherits it, so a user can meet it.
pub(crate) const RUN_VAR: &str = "GCT_SUPERVISED_RUN";

/// How many supervised runs may be nested, each started by the one before. A
/// step may start a test binary whose step starts another; a copy that does
/// not recognise itself (a `main` that sets a variable with a new name each
/// time, or empties the temporary folder) would start copies without end, so
/// the ninth is refused. Decided in unit EF.
const MOST_NESTED: u32 = 8;

/// How many runs of one binary with one set of arguments may wait at once for
/// their copy before another is refused: the bound that holds when `main`
/// removes the variable. Far above what runs started side by side reach, as
/// each waits only while its copy runs the code before `run()`. Decided in the
/// fix round of unit EF.
const MOST_WAITING: usize = 32;

/// A waiting supervisor refreshes its file's time this often; a file not
/// refreshed for `FRESH` is a killed supervisor's leftover and is not counted.
const HEARTBEAT: Duration = Duration::from_secs(1);
const FRESH: Duration = Duration::from_secs(10);

const FILE_HEAD: &str = "gherkin-cargo-test run 1";

/// Names of features and scenarios on one line, as the sibling's `oneLine`.
fn one_line(text: &str) -> String {
    text.replace("\r\n", "\\n").replace('\n', "\\n")
}

/// Print a line of the runner's own, named and framed.
fn say(name: RefusalName, place: &Place, message: &str) {
    refusal::say_own(&refusal::frame_text(name, place, message));
}

// --- One run for each process -----------------------------------------------

/// The calls of `run()` in this process.
struct Runs {
    called: bool,
    /// The line of a later call in a process that is not a copy.
    second: Option<String>,
}

static RUNS: Mutex<Runs> = Mutex::new(Runs {
    called: false,
    second: None,
});

fn runs() -> MutexGuard<'static, Runs> {
    RUNS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Held by the first call of `run()`, which leaves it only by a panic.
pub(crate) struct FirstRun(());

/// An unwinding that would leave `run()` in the first process ends the process
/// here, red: none of the user's code runs in that `run()`, and a `main` that
/// caught the panic would end green with no scenario run. In the copy the
/// unwinding goes on, and the first process judges how the copy ends. The panic
/// itself was printed by the hook.
impl Drop for FirstRun {
    fn drop(&mut self) {
        // Not yet asked whether this is the copy: the only step before that
        // question reads the arguments, which panics on a word that is not
        // Unicode. That is the first process, or a copy whose own path is not
        // Unicode; 101 either way.
        if COPY.get().is_some_and(Option::is_some) {
            return;
        }
        // A second call that waits has its line said, as it cannot say it.
        let line = runs().second.clone();
        if let Some(line) = line {
            // The call that waits may hold the lock of standard error for
            // good: the line is then lost and the process ends all the same.
            let _ = std::thread::Builder::new().spawn(|| {
                std::thread::sleep(LAST_BOUND);
                exit(RED)
            });
            refusal::say_own(&line);
        }
        exit(RED)
    }
}

const SECOND_RUN: &str = "run() was called a second time in this process. One process gives one verdict, so the run is red. Call run() once, as the last act of main, and give each feature folder a test target of its own.";

/// The door of `run()`: the first call of this process gets its hold, and a
/// later one (`second-run`) never returns. In the copy it reports the line and
/// ends the copy; the supervising process says it. In the first process it
/// keeps the line and waits, for the first call ends the process (also when it
/// unwinds, see `FirstRun`) and must not leave its copy behind.
pub(crate) fn only_run(at: &Location<'_>) -> FirstRun {
    if !std::mem::replace(&mut runs().called, true) {
        return FirstRun(());
    }
    let place = refusal::caller_place(at, "call");
    let line = one_line(&refusal::frame_text(
        RefusalName::SecondRun,
        &place,
        SECOND_RUN,
    ));
    if let Some(copy) = this_copy() {
        // Where the report cannot be written, this process says the line
        // itself, and then why.
        copy.tell_or(format!("second-run {line}\n").as_bytes(), || {
            refusal::say_own(&line)
        });
        exit(RED)
    }
    runs().second.get_or_insert(line);
    loop {
        std::thread::park();
    }
}

// --- The copy's side ----------------------------------------------------------

/// The copy's hold on the run's file.
pub(crate) struct Copy {
    file: File,
    run_id: String,
    /// The digest of the working folder the first process was in at `run()`.
    folder: String,
    /// What the first process was about to run: one digest for each of `PARTS`.
    what: [String; 3],
    next: AtomicU64,
}

static COPY: OnceLock<Option<Copy>> = OnceLock::new();

/// This process as the supervised copy of a run, or None when it is not one.
/// Settled once, at the first call.
pub(crate) fn this_copy() -> Option<&'static Copy> {
    COPY.get_or_init(|| {
        take_the_file().unwrap_or_else(|why| {
            // The variable names a file that is there and cannot be taken: to
            // go on would be to guess which process this is.
            start_failed(&why)
        })
    })
    .as_ref()
}

/// The depth and the path in the variable, if it holds what the runner writes.
fn run_var() -> Option<(u32, PathBuf)> {
    let value = std::env::var_os(RUN_VAR)?;
    let value = value.to_str()?;
    let (depth, path) = value.split_once(':')?;
    Some((depth.parse().ok()?, PathBuf::from(path)))
}

fn take_the_file() -> Result<Option<Copy>, String> {
    let Some((_, path)) = run_var() else {
        return Ok(None);
    };
    let fault =
        |e: std::io::Error| format!("the run's file {} cannot be taken: {e}", path.display());
    // Only the variable set by hand names anything else; a pipe would block.
    if fs::metadata(&path).is_ok_and(|meta| !meta.is_file()) {
        return Err(fault(ErrorKind::InvalidInput.into()));
    }
    let mut file = match open_the_run_file(&path) {
        Ok(file) => file,
        // Taken already: this process was started by the copy.
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(fault(e)),
    };
    let mut head = Vec::new();
    file.read_to_end(&mut head).map_err(fault)?;
    let Some((run_id, folder, what)) = read_head(&head) else {
        return Ok(None);
    };
    match fs::remove_file(&path) {
        Ok(()) => Ok(Some(Copy {
            file,
            run_id,
            folder,
            what,
            next: AtomicU64::new(1),
        })),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fault(e)),
    }
}

/// The copy's way to open the run's file: to read its first line, to write its
/// reports after it (the reading leaves the cursor at the end, and only the
/// copy writes once it runs) and to empty it (`tell_or`). Not to append:
/// Windows lets no file that is open to append be emptied.
fn open_the_run_file(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().read(true).write(true).open(path)
}

/// The run id, the folder's digest and the three of `PARTS` in the first line,
/// when that line is for this process. NOT SETTLED BY THE CONTRACT: a line
/// that lacks one of these words (only another build of the runner writes one)
/// is for no process, like any other line the runner does not write.
fn read_head(head: &[u8]) -> Option<(String, String, [String; 3])> {
    let line = std::str::from_utf8(head).ok()?.lines().next()?;
    let mut words = line.strip_prefix(FILE_HEAD)?.split_whitespace();
    let (run_id, who, folder) = (words.next()?, words.next()?, words.nth(1)?);
    let what = [words.next()?, words.next()?, words.next()?].map(str::to_string);
    let me = identity(&std::env::current_exe().ok()?);
    (who == me).then(|| (run_id.to_string(), folder.to_string(), what))
}

/// The working folder in its canonical form: a folder reached through a link,
/// and the verbatim form on Windows, are the same folder in both processes.
fn working_folder() -> Result<PathBuf, String> {
    std::env::current_dir()
        .and_then(fs::canonicalize)
        .map_err(|e| format!("the working folder cannot be read: {e}"))
}

/// The working folder as the run's file holds it: a digest, so that the file
/// holds nothing of the machine in clear.
fn folder_digest(folder: &Path) -> String {
    crate::sha256::hex(folder.as_os_str().as_encoded_bytes())
}

/// A digest of what tells the copy from a process its `main` started before
/// it came to `Features::run()`: the binary, the arguments, the names of the
/// variables. Not their values, nor the working folder: a `main` may change
/// those differently each time it runs. A digest, so that the file holds
/// nothing of the environment.
///
/// The names as a child of this process gets them: `Command` gives one of two
/// names that the system takes for one (on Windows, two that differ in letter
/// case only; on Unix, one name given twice), and so the copy has one.
fn identity(exe: &Path) -> String {
    let mut as_given = Command::new(exe);
    as_given.envs(std::env::vars_os());
    let mut names: Vec<_> = as_given
        .get_envs()
        .map(|(name, _)| name.to_os_string())
        .filter(|name| name != RUN_VAR)
        .collect();
    names.sort();
    digest(exe, names.into_iter().map(|n| (b'n', n)))
}

/// The binary and the arguments: what a `main` cannot change from one level of
/// a chain to the next.
fn kindred(exe: &Path) -> String {
    digest(exe, std::iter::empty())
}

fn digest(exe: &Path, more: impl Iterator<Item = (u8, OsString)>) -> String {
    let mut text = Vec::new();
    let args = std::env::args_os().skip(1);
    for (kind, word) in std::iter::once((b'b', exe.as_os_str().to_os_string()))
        .chain(args.map(|a| (b'a', a)))
        .chain(more)
    {
        text.push(kind);
        text.extend_from_slice(word.as_encoded_bytes());
        text.push(0);
    }
    crate::sha256::hex(&text)
}

/// What the two processes compare, as the line names each part
/// (`Features::about_to_run` gives their digests in this order).
const PARTS: [&str; 3] = [
    "the feature files (their names or their text)",
    "the manifest's place",
    "the names given to .feature, .wip, .wip_scenarios or .need, or .every_need_met",
];

impl Copy {
    /// Whether this copy is about to run what the first process was; when not,
    /// the line is said here, naming each part that differs. The code before
    /// `run()` runs in both processes, and may have brought this one elsewhere.
    pub(crate) fn runs_the_same(&self, mine: &[String; 3]) -> bool {
        let differ: Vec<&str> = PARTS
            .iter()
            .zip(self.what.iter().zip(mine))
            .filter(|(_, (theirs, mine))| theirs != mine)
            .map(|(part, _)| *part)
            .collect();
        if differ.is_empty() {
            return true;
        }
        say_start_failed(&format!(
            "it was about to run something else than the first process. Not the same: {}. The code before run() runs in both processes. Let main take every path it uses from env!(\"CARGO_MANIFEST_DIR\") or from another fixed path, and none from the working folder, and write no feature file whose text changes from one start to the next. If a feature file was saved while the run started, run again",
            differ.join("; ")
        ));
        false
    }

    /// Whether this copy came to `run()` in the folder the first process was
    /// in; when not, the line is said here. The copy starts in the folder the
    /// first process had at `run()`, and its `main` runs again, so a `main`
    /// that moves by a path that depends on the working folder moves twice and
    /// could run other feature files, green. The first process cannot know
    /// the folder it started in (no unsafe code, no new dependency).
    pub(crate) fn in_the_first_folder(&self) -> bool {
        let why = match working_folder() {
            Ok(real) if folder_digest(&real) == self.folder => return true,
            // The words of this cause and of the frame are the owner's
            // (2026-12-29). The folder is shown as the system names it, not in
            // the canonical form (verbatim on Windows).
            Ok(real) => {
                let shown = std::env::current_dir().unwrap_or(real);
                format!(
                    "it reached run() in the working folder {}, not the folder the first process was in. The code before run() runs in both processes, and the second one starts in the folder the first one had reached. Let main take every path it uses, and the folder it changes to, from env!(\"CARGO_MANIFEST_DIR\") or from another fixed path, and none from the working folder",
                    one_line(&crate::place_text_of(&shown))
                )
            }
            Err(why) => why,
        };
        say_start_failed(&why);
        false
    }

    /// One report, written with a single call. Every report of the copy comes
    /// through here (`tell_or`): a report that cannot be written ends this
    /// process at once, so a run whose supervisor cannot be told what happened
    /// is never green.
    fn tell(&self, report: &[u8]) {
        self.tell_or(report, || {});
    }

    /// `tell`, with what is still to be done where the report cannot be
    /// written, before the line of it is said.
    fn tell_or(&self, report: &[u8], before_the_end: impl FnOnce()) {
        let me = std::thread::current().id();
        // Held over the write: after a write that failed, no thread writes, so
        // nothing is read as a part of a report that was cut.
        let mut lost = LOST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(first) = *lost {
            drop(lost);
            // The thread that found it ends the process. It comes here again
            // only from a destructor that its own end runs.
            if first == me {
                return;
            }
            loop {
                std::thread::park();
            }
        }
        let Err(e) = (&self.file).write_all(report) else {
            return;
        };
        *lost = Some(me);
        drop(lost);
        // What the file holds is no account of the run now: emptied, it is
        // judged as a copy that reported nothing, which is red and places no
        // manifest, however this process comes to end. Another thread may be
        // ending it with 0 already, so this comes first. A
        // file that cannot be emptied stays as it was cut.
        let _ = self.file.set_len(0);
        // A thread that is held for good may hold the lock of standard error,
        // which the line below waits for, or be waited for by a destructor
        // that the exit runs: neither would end. Only an abort ends the
        // process then.
        let _ = std::thread::Builder::new().spawn(|| {
            std::thread::sleep(LAST_BOUND);
            std::process::abort();
        });
        before_the_end();
        refusal::say_own(&refusal::frame_text(
            RefusalName::CopyReportFailed,
            &Place::Unplaced,
            &report_failed(&e.to_string()),
        ));
        exit(RED)
    }

    /// Before the first trial: how many scenarios this run is to run, the
    /// manifest it owes when every one has ended, and how many check trials
    /// of the runner's own it is to run. `withheld` is a manifest the run
    /// asked for, over every scenario, that something else withholds: a run
    /// that ends early still may not be green (D134). All in one report, so
    /// that no end of the process leaves a part of it unsaid. The count of
    /// checks has a line of its own because a path may hold spaces.
    pub(crate) fn plan(
        &self,
        to_run: usize,
        checks: usize,
        owed: Option<&str>,
        withheld: Option<&str>,
    ) {
        let owed = owed.map_or_else(String::new, |path| format!(" {}", one_line(path)));
        let withheld =
            withheld.map_or_else(String::new, |path| format!("withheld {}\n", one_line(path)));
        self.tell(format!("plan {to_run}{owed}\nchecks {checks}\n{withheld}").as_bytes());
    }

    /// A check of the runner's own failed: the run is not green, however it
    /// comes to its end (D17). Its name is for the line of an early end.
    pub(crate) fn check_failed(&self, name: &str) {
        self.tell(format!("failed-check {}\n", one_line(name)).as_bytes());
    }

    /// A check of the runner's own has ended, however it ended: a run in
    /// which one that was due has not ended is not over (D176).
    pub(crate) fn check_ended(&self) {
        self.tell(b"check-ended\n");
    }

    /// A scenario starts; its number names it at its end.
    pub(crate) fn start(&self, name: &str) -> u64 {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        self.tell(format!("start {number} {}\n", one_line(name)).as_bytes());
        number
    }

    pub(crate) fn ended(&self, number: u64, passed: bool) {
        let how = if passed { "passed" } else { "failed" };
        self.tell(format!("{how} {number}\n").as_bytes());
    }

    /// Write the pending file and hand its bytes to the supervisor.
    pub(crate) fn write_pending(&self, manifest: &Path, text: &str) -> Result<(), Fault> {
        let real = placing::real_place(manifest)?;
        placing::write_pending(&real, text, &self.run_id)?;
        // A run whose report is lost leaves no pending file of its own. A
        // failure to remove it is not said: the run is red with its line.
        self.tell_or(&manifest_report(&real, text), || {
            let _ = placing::remove_own_pending(&real, &self.run_id);
        });
        Ok(())
    }

    /// The last report: the code this process is about to end with.
    pub(crate) fn finished(&self, code: i32) {
        self.tell(format!("finished {code}\n").as_bytes());
    }
}

/// How long the thread that found the loss has to say its line and to end the
/// process.
const LAST_BOUND: Duration = Duration::from_secs(5);

/// The thread of the copy that found that the run's file cannot be written.
static LOST: Mutex<Option<ThreadId>> = Mutex::new(None);

/// The words of `copy-report-failed` for a copy that cannot write its report:
/// here and nowhere else.
fn report_failed(reason: &str) -> String {
    format!(
        "the supervised copy cannot write its report to the run's file in the system's temporary folder: {}. The run is red: what is not reported cannot be judged. Make sure that this process can write there (a full disk or a limit on file size prevents it), and run again.",
        one_line(reason)
    )
}

/// The words of `copy-report-failed` for a report that the first process
/// cannot read: here and nowhere else.
fn report_unread(reason: &str) -> String {
    format!(
        "the report of the supervised copy cannot be read: {}. The run is red: what is not reported cannot be judged.",
        one_line(reason)
    )
}

/// The words of `copy-end-unknown`: here and nowhere else.
fn end_unknown(reason: &str) -> String {
    format!(
        "the supervised copy ran, but the system does not say how it ended: {}. The run is red and places no manifest. On Unix, do not start the test binary with the signal SIGCHLD ignored, and let no code in main wait for a process it did not start.",
        one_line(reason)
    )
}

/// A refusal was put on record in this process. The supervisor must know it
/// even if something ends the copy before `Features::run` reads the record.
pub(crate) fn note_refusal() {
    if let Some(Some(copy)) = COPY.get() {
        copy.tell(b"refused\n");
    }
}

/// The report of a manifest: both lengths come first, so that neither the path
/// nor the text can end it early, whatever bytes they hold.
fn manifest_report(real: &Path, text: &str) -> Vec<u8> {
    let path = path_bytes(real);
    let mut report = format!("manifest {} {}\n", path.len(), text.len()).into_bytes();
    report.extend_from_slice(&path);
    report.extend_from_slice(text.as_bytes());
    report.push(b'\n');
    report
}

// On Unix and on Windows a path crosses to the supervisor as the system holds
// it and never as text: a name need not be Unicode.

#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(windows)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let units = path.as_os_str().encode_wide();
    units.flat_map(u16::to_le_bytes).collect()
}

#[cfg(windows)]
fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let units = bytes
        .chunks_exact(2)
        .map(|u| u16::from_le_bytes([u[0], u[1]]));
    PathBuf::from(OsString::from_wide(&units.collect::<Vec<u16>>()))
}

// Any other system: as text, so a path that is not Unicode is changed there.

#[cfg(not(any(unix, windows)))]
fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

#[cfg(not(any(unix, windows)))]
fn path_from(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

/// The line for a manifest withheld from a red run that no row of it explains
/// (the owner, 2026-12-29). It has no name. The sentence after the program's
/// name is for both runners; `manifest` is the manifest's place as a message
/// names it.
pub(crate) fn say_withheld(manifest: &str) {
    refusal::say_line(&withheld_line(manifest));
}

fn withheld_line(manifest: &str) -> String {
    format!(
        "{}the manifest {} was withheld: the run is red and no row of it reads failed. A manifest already in that place is not this run's.",
        refusal::PREFIX,
        one_line(manifest)
    )
}

/// The line for a manifest that was not written or placed (D166): the
/// sibling's name and words. `manifest` is the manifest's place, and `cwd` the
/// folder places are seen from: the one the run built its
/// trials in.
pub(crate) fn say_fault(cwd: &Path, manifest: &str, fault: &Fault) {
    let (name, place, message) = fault_line(cwd, manifest, fault);
    say(name, &place, &message);
}

fn fault_line(cwd: &Path, manifest: &str, fault: &Fault) -> (RefusalName, Place, String) {
    let first = |reason: &str| reason.lines().next().unwrap_or("").to_string();
    let (name, message) = match fault {
        Fault::Foreign(path) => {
            return (
                RefusalName::ForeignPendingFile,
                Place::File(crate::place_path_from(cwd, path)),
                FOREIGN_PENDING.to_string(),
            )
        }
        Fault::Io(reason) => (
            RefusalName::ManifestPlacingFailed,
            format!(
                "the manifest could not be placed when the process ended: {}. The run is red. \
                 Make the manifest's path one this process can write, a file in a folder that exists, and run again.",
                first(reason)
            ),
        ),
        // The sibling's words too. D173 rules the run red, while the manifest
        // stays in its place.
        Fault::PendingLeft(reason) => (
            RefusalName::ManifestPlacingFailed,
            format!(
                "the manifest was placed, and its pending file could not be removed: {}. The run is red. \
                 Remove that file, make sure this process can remove files in its folder, and run again.",
                first(reason)
            ),
        ),
    };
    (name, Place::File(manifest.to_string()), message)
}

/// The sibling's words, byte for byte.
pub(crate) const FOREIGN_PENDING: &str = "this file has the name of the manifest's pending file and does not carry the runner's mark, so the runner does not touch it and writes no manifest. Move or remove it.";

// --- What the copy reported -----------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Running,
    Passed,
    Failed,
}

/// The manifest the copy wrote as a pending file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    real: PathBuf,
    text: String,
}

/// The run's file, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Report {
    /// How many scenarios the run was to run; None when the copy never came
    /// to that point.
    to_run: Option<usize>,
    /// The manifest the run owes, as a message names it.
    owed: Option<String>,
    /// The manifest a full run asked for and may not write.
    withheld: Option<String>,
    /// Number, name and state, in the order they started.
    scenarios: Vec<(u64, String, State)>,
    /// The scenario whose failure was reported first.
    failed_first: Option<String>,
    refused: bool,
    /// The line of a second call of `run()`.
    second_run: Option<String>,
    /// The check of the runner's own whose failure was reported first; empty
    /// for a line that names none.
    failed_check: Option<String>,
    /// How many check trials of the runner's own the run was to run, and how
    /// many of them have ended. A report that does not say (one written
    /// before the plan) names none.
    checks: usize,
    checks_ended: usize,
    written: Option<Written>,
    finished: Option<i32>,
}

/// Read the lines after the first. A last line without its line feed was cut
/// short by a kill and is not read.
fn read_report(bytes: &[u8]) -> Report {
    let mut report = Report::default();
    let mut index = std::collections::HashMap::new();
    let mut rest = bytes;
    while let Some(end) = rest.iter().position(|b| *b == b'\n') {
        let line = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let (word, tail) = line.split_once(' ').unwrap_or((&line, ""));
        match word {
            "plan" => {
                let (count, owed) = tail
                    .split_once(' ')
                    .map_or((tail, None), |(count, path)| (count, Some(path)));
                let count: usize = count.parse().unwrap_or(0);
                report.to_run = Some(count);
                report.owed = owed.map(str::to_string);
            }
            "start" => {
                let (number, name) = tail.split_once(' ').unwrap_or((tail, ""));
                let number = number.parse().unwrap_or(0);
                index.insert(number, report.scenarios.len());
                let scenario = (number, name.to_string(), State::Running);
                report.scenarios.push(scenario);
            }
            "passed" | "failed" => {
                let at = tail.parse().ok().and_then(|n: u64| index.get(&n));
                if let Some(at) = at {
                    let (_, name, state) = &mut report.scenarios[*at];
                    *state = State::Passed;
                    if word == "failed" {
                        *state = State::Failed;
                        report.failed_first.get_or_insert_with(|| name.clone());
                    }
                }
            }
            "checks" => report.checks = tail.parse().unwrap_or(0),
            "check-ended" => report.checks_ended += 1,
            "refused" => report.refused = true,
            "second-run" => {
                report.second_run.get_or_insert_with(|| tail.to_string());
            }
            "failed-check" => {
                report.failed_check.get_or_insert_with(|| tail.to_string());
            }
            "withheld" => report.withheld = Some(tail.to_string()),
            "manifest" => {
                let sizes = tail
                    .split_once(' ')
                    .and_then(|(p, t)| Some((p.parse::<usize>().ok()?, t.parse::<usize>().ok()?)));
                let Some((path, text)) = sizes.filter(|(p, t)| rest.get(p + t) == Some(&b'\n'))
                else {
                    break;
                };
                report.written =
                    std::str::from_utf8(&rest[path..path + text])
                        .ok()
                        .map(|t| Written {
                            real: path_from(&rest[..path]),
                            text: t.to_string(),
                        });
                rest = &rest[path + text + 1..];
            }
            "finished" => report.finished = tail.parse().ok(),
            _ => {}
        }
    }
    report
}

// --- The judgement --------------------------------------------------------------

/// How the system says the copy ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Code(i32),
    /// By a signal: its number, when the system gave one.
    Signal(Option<i32>),
}

impl Ended {
    fn of(status: ExitStatus) -> Ended {
        match status.code() {
            Some(code) => Ended::Code(code),
            None => Ended::Signal(signal_of(status)),
        }
    }
}

#[cfg(unix)]
fn signal_of(status: ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(&status)
}

#[cfg(not(unix))]
fn signal_of(_: ExitStatus) -> Option<i32> {
    None
}

/// What the supervisor does: the code it ends with, the one line it prints,
/// and whether it moves the pending file into place.
#[derive(Debug, PartialEq, Eq)]
struct Verdict {
    code: i32,
    line: Option<String>,
    place: bool,
}

/// libtest's code for a failed run.
const RED: i32 = 101;

fn red(name: RefusalName, message: String) -> Verdict {
    Verdict {
        code: RED,
        line: Some(refusal::frame_text(name, &Place::Unplaced, &message)),
        place: false,
    }
}

/// The clause of `early-exit` for an exit with code 0 between two scenarios:
/// none running, none failed, some not yet run. The owner approved it on
/// 2026-12-25 with the short ending (the words of row 17 had no form for it);
/// the same text in both runners: change it here and nowhere else.
const BEFORE_EVERY_SCENARIO: &str = "before every scenario had run";

/// The clause of `early-exit` for an exit with code 0 after every scenario
/// passed and before a check trial of the runner's own that was due had
/// ended. Approved as the one above.
const BEFORE_EVERY_CHECK: &str = "before every check of the runner had run";

/// How a line of `early-exit` ends. Each form names its ending where it is
/// raised, in `judge`: with a step to speak of (a scenario is running), or
/// without one. The same words in both runners.
const REMOVE_OR_FAIL: &str = "Remove the exit call, or let the step fail.";
const REMOVE: &str = "Remove the exit call.";

fn early_exit(what: String, ending: &str) -> Verdict {
    // The sibling's words for one scenario, byte for byte.
    red(
        RefusalName::EarlyExit,
        format!("the process ended early, with code 0, {what}. The run is red. {ending}"),
    )
}

fn stopped(how: &str, with_code: &str) -> Verdict {
    red(
        RefusalName::CopyStopped,
        format!(
            "the supervised copy {how} before it finished. The run is red{with_code}. Code of the test program may have ended the process (main, a definer, the check of a need, or a step), or something outside stopped it, such as a job's time limit. Find which: the output above may show it."
        ),
    )
}

/// The verdict of a run, from what the copy reported and how it ended.
fn judge(report: &Report, ended: Ended) -> Verdict {
    // Before everything else: however the copy went on to end, a second call
    // of `run()` is the one line of the run.
    if let Some(line) = &report.second_run {
        return Verdict {
            code: RED,
            line: Some(line.clone()),
            place: false,
        };
    }
    let code = match ended {
        Ended::Code(code) => code,
        // D20: red on every operating system alike.
        Ended::Signal(signal) => {
            let signal = signal.map_or("unknown".to_string(), |s| s.to_string());
            return stopped(&format!("was stopped by signal {signal}"), "");
        }
    };
    let running: Vec<&str> = report
        .scenarios
        .iter()
        .filter(|(_, _, state)| *state == State::Running)
        .map(|(_, name, _)| name.as_str())
        .collect();
    let every_scenario_ended =
        running.is_empty() && report.to_run.is_some_and(|n| report.scenarios.len() >= n);

    // The copy ended as it said it would: its code is the run's (D17). A
    // complete run with failed scenarios places its manifest, as in 0.12.0.
    if report.finished == Some(code) && (code != 0 || running.is_empty()) {
        if code == 0 && report.refused {
            // Raised after the copy read its record, by a thread that outlived
            // the scenarios: the run is red. A raised refusal was printed by
            // the panic hook.
            return Verdict {
                code: RED,
                line: None,
                place: false,
            };
        }
        if code == 0 && report.owed.is_some() && report.written.is_none() {
            return unplaced(report);
        }
        return Verdict {
            code,
            line: None,
            place: every_scenario_ended && report.written.is_some() && !report.refused,
        };
    }
    // D18: a failure code is kept, also when the copy was about to end with
    // another.
    if code != 0 {
        let kept = stopped(
            &format!("ended with code {code}"),
            &format!(" with code {code}"),
        );
        return Verdict { code, ..kept };
    }

    // From here the copy ended with 0 and never said it would. The first
    // line that fits holds.
    match running.as_slice() {
        [] => {}
        [one] => {
            let what = format!("while the scenario \"{one}\" was running");
            return early_exit(what, REMOVE_OR_FAIL);
        }
        // The plural form is this runner's own; its separators are not fixed
        // (map question 15): quoted and joined as the sibling's
        // `pending-timer` line does, in the order they started.
        several => {
            let names: Vec<String> = several.iter().map(|n| format!("\"{n}\"")).collect();
            let what = format!("while these scenarios were running: {}", names.join("; "));
            return early_exit(what, REMOVE_OR_FAIL);
        }
    }
    // The first that failed (the owner, 2026-12-29).
    if let Some(failed) = &report.failed_first {
        let what = format!("after the scenario \"{failed}\" had failed");
        return early_exit(what, REMOVE);
    }
    // A check of the runner's own that failed, the first one (the owner,
    // 2026-12-29), also where its trial carries a refusal.
    if let Some(check) = report.failed_check.as_deref().filter(|c| !c.is_empty()) {
        let what = format!("after the runner's own check \"{check}\" had failed");
        return early_exit(what, REMOVE);
    }
    // No clause of `early-exit` is known to be true, or the cause of the red
    // is not the exit alone (D20: a half-finished run reported as a success is
    // what it forbids): a refusal is on record that no check has shown
    // failing, the copy was about to end red, or it had not counted its
    // tests (`main`, a definer or the check of a need ended it). A check line
    // with no name, which no copy of this version writes, is here too.
    if report.refused
        || report.failed_check.is_some()
        || report.finished.is_some()
        || report.to_run.is_none()
    {
        return stopped("ended with code 0", "");
    }
    // Between two scenarios, or before the first: some had not run.
    if !every_scenario_ended {
        return early_exit(BEFORE_EVERY_SCENARIO.to_string(), REMOVE);
    }
    // Every scenario ended and passed (D103). D176 (the owner, 2026-12-24, on
    // a condition; unit X): a clean run is one in which every scenario passed
    // AND every check trial that the selection lets run has ended. A check
    // that had not run can be the one that would have failed, so an exit that
    // leaves it out is no green run. The owner approved the clause and its
    // short ending on 2026-12-25. Asked before the manifest (the owner,
    // 2026-12-30): a run in which a check was still due was cut short,
    // whatever it owed.
    if report.checks_ended < report.checks {
        return early_exit(BEFORE_EVERY_CHECK.to_string(), REMOVE);
    }
    // Every check ended too, so only the placing was left. Where a manifest
    // was asked for and is not placed, the run is red (D134; map question 19).
    if report.owed.is_some() || report.withheld.is_some() {
        return unplaced(report);
    }
    // No scenario was to run, so none that passed makes the run green: an
    // exit before the runner said it had finished is red (the owner,
    // 2026-12-29). Asked last, so that the lines above stand where they hold.
    if report.to_run == Some(0) {
        return stopped("ended with code 0", "");
    }
    // Green, and no line about the exit.
    Verdict {
        code: 0,
        line: None,
        place: false,
    }
}

fn unplaced(report: &Report) -> Verdict {
    // The sibling's words, byte for byte.
    red(
        RefusalName::UnplacedManifest,
        format!(
            "the run ended before its manifest {} was placed. Where a manifest was asked for and none is placed, the run cannot be green. Let the process end by itself after the last scenario.",
            report
                .owed
                .as_deref()
                .or(report.withheld.as_deref())
                .unwrap_or("")
        ),
    )
}

/// The verdict over what the run's file held, or over the error that reading
/// it gave, with the report that was judged. `second` is a second call of
/// `run()` that this process saw.
fn judge_read(
    read: std::io::Result<Vec<u8>>,
    second: Option<String>,
    ended: Ended,
) -> (Report, Verdict) {
    let (mut report, unread) = match read {
        Ok(bytes) => (read_report(&bytes), None),
        Err(e) => (Report::default(), Some(e)),
    };
    report.second_run = report.second_run.or(second);
    // The owner, 2026-12-30: a report that cannot be read is
    // `copy-report-failed`, the copy's own failure code kept (D18).
    // Two ends stand as before, decided narrowly: a signal's line is true and
    // names the cause, and a second call of `run()` that this process saw
    // needs no report.
    let verdict = match (unread, ended) {
        (Some(e), Ended::Code(code)) if report.second_run.is_none() => {
            let lost = red(RefusalName::CopyReportFailed, report_unread(&e.to_string()));
            Verdict {
                code: if code == 0 { RED } else { code },
                ..lost
            }
        }
        _ => judge(&report, ended),
    };
    (report, verdict)
}

// --- The supervisor ---------------------------------------------------------------

/// D59: the copy could not start, so nothing runs.
fn start_failed(why: &str) -> ! {
    say_start_failed(why);
    exit(RED)
}

fn say_start_failed(why: &str) {
    // The binary by its file name only (decision 18 of 2026-12-29), for every
    // cause of this name: a path relative to the folder the copy moved to leads
    // nowhere from where the reader stands.
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "this test binary".to_string());
    // The file's name and the cause may hold a line feed: one line all the
    // same.
    say(
        RefusalName::CopyStartFailed,
        &Place::Unplaced,
        &one_line(&format!(
            "the supervised copy of {exe} could not start the run: {why}. This run ran no scenario; the runner never runs without supervision. Fix the cause named and run again."
        )),
    );
}

/// The project that holds the temporary folder, if one does: a folder with a
/// `Cargo.toml` that is above (or is) both the working folder and the
/// temporary folder. Decided in unit EF: assumption 5 says "inside the
/// project" and not how the project is found. The working folder alone would
/// refuse a binary started by hand from `/`.
fn project_around(cwd: &Path, temp: &Path, is_project: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    cwd.ancestors()
        .find(|dir| temp.starts_with(dir) && is_project(dir))
        .map(Path::to_path_buf)
}

/// The runs that wait, in the folder `temp`, for a copy to take their file:
/// the fresh files of this binary whose first line names the same binary and
/// arguments. A file that cannot be read (another user's) is not counted.
fn waiting(temp: &Path, binary: &str, kin: &str) -> std::io::Result<usize> {
    let prefix = format!("gherkin-cargo-test-{binary}-");
    let counted = |entry: &fs::DirEntry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(&prefix) || !name.ends_with(".run") {
            return false;
        }
        // `DirEntry::metadata` follows no link.
        let fresh = entry
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .is_some_and(|m| {
                // A time ahead of the clock (it stepped back) counts only
                // while it is near: a dead file never stays fresh for good.
                m.modified()
                    .is_ok_and(|at| at.elapsed().unwrap_or_else(|ahead| ahead.duration()) < FRESH)
            });
        let mut head = Vec::new();
        fresh
            && File::open(entry.path())
                .and_then(|f| f.take(256).read_to_end(&mut head))
                .is_ok()
            && String::from_utf8_lossy(&head)
                .lines()
                .next()
                .and_then(|line| line.strip_prefix(FILE_HEAD))
                .is_some_and(|words| words.split_whitespace().nth(2) == Some(kin))
    };
    Ok(fs::read_dir(temp)?.flatten().filter(counted).count())
}

/// Refresh the file's time while it has its name, that is until a copy takes
/// it. A thread that cannot start or a time that cannot be set leaves a file
/// that ages out of the count.
fn keep_fresh(file: &File, path: PathBuf) {
    let Ok(file) = file.try_clone() else { return };
    let _ = std::thread::Builder::new().spawn(move || loop {
        std::thread::sleep(HEARTBEAT);
        if !path.exists() || file.set_modified(SystemTime::now()).is_err() {
            return;
        }
    });
}

/// Make the run's file, with its first line, which holds what this process is
/// about to run. Gives the file, its path and the run id.
fn make_the_file(exe: &Path, what: &[String; 3]) -> Result<(File, PathBuf, String), String> {
    let temp = std::env::temp_dir();
    let fault = |e: std::io::Error| {
        format!(
            "the run's file cannot be made in the temporary folder {}: {e}",
            temp.display()
        )
    };
    let real_temp = fs::canonicalize(&temp).map_err(fault)?;
    let cwd = working_folder()?;
    let is_project = |dir: &Path| dir.join("Cargo.toml").is_file();
    if let Some(project) = project_around(&cwd, &real_temp, &is_project) {
        return Err(format!(
            "the temporary folder {} is inside the project {}, where a run leaves nothing but its manifest",
            temp.display(),
            project.display()
        ));
    }
    let run_id = placing::new_run_id();
    let binary = exe
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kin = kindred(exe);
    if waiting(&real_temp, &binary, &kin).map_err(fault)? >= MOST_WAITING {
        return Err(format!(
            "{MOST_WAITING} runs of this binary with these arguments are waiting for their copy to \
             take its file in {}. Either the code before the run removes the variable {RUN_VAR}, so \
             that each copy starts another: stop removing it. Or that many runs of this binary were \
             started at once: start fewer at once",
            temp.display()
        ));
    }
    // The variable carries the path as text.
    let path = real_temp.join(format!("gherkin-cargo-test-{binary}-{run_id}.run"));
    if path.to_str().is_none() {
        return Err(format!(
            "the path of the run's file is not valid UTF-8: {}",
            path.display()
        ));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(fault)?;
    let head = format!(
        "{FILE_HEAD} {run_id} {} {kin} {} {}\n",
        identity(exe),
        folder_digest(&cwd),
        what.join(" ")
    );
    if let Err(e) = file.write_all(head.as_bytes()) {
        let _ = fs::remove_file(&path);
        return Err(fault(e));
    }
    Ok((file, path, run_id))
}

/// Start the copy, wait for it, judge it, place its manifest, and end this
/// process with the run's code. Called by `Features::run` in every process
/// that is not a copy.
pub(crate) fn supervise(what: &[String; 3]) -> ! {
    let depth = run_var().map_or(0, |(depth, _)| depth).saturating_add(1);
    if depth > MOST_NESTED {
        start_failed(&format!(
            "{MOST_NESTED} supervised runs are nested already, each started by the one before, \
             so a step starts its own test target without end, or the code before the run \
             empties the temporary folder or gives a variable a new name each time"
        ));
    }
    let exe = std::env::current_exe().unwrap_or_else(|e| start_failed(&e.to_string()));
    let (mut file, path, run_id) =
        make_the_file(&exe, what).unwrap_or_else(|why| start_failed(&why));
    // The three standard streams are inherited.
    let spawned = Command::new(&exe)
        .args(std::env::args_os().skip(1))
        .env(RUN_VAR, format!("{depth}:{}", path.display()))
        .spawn();
    let status = spawned.map(|mut child| {
        keep_fresh(&file, path.clone());
        child.wait()
    });
    // Gone already when the copy took it.
    let _ = fs::remove_file(&path);
    let status = status.unwrap_or_else(|e| start_failed(&e.to_string()));
    // It started, so "no scenario ran" would be untrue.
    let status = status.unwrap_or_else(|e| {
        refusal::say_own(&refusal::frame_text(
            RefusalName::CopyEndUnknown,
            &Place::Unplaced,
            &end_unknown(&e.to_string()),
        ));
        exit(RED)
    });

    let mut bytes = Vec::new();
    let read = file
        .seek(SeekFrom::Start(0))
        .and_then(|_| file.read_to_end(&mut bytes))
        .map(|_| bytes);
    let second = runs().second.clone();
    let (report, mut verdict) = judge_read(read, second, Ended::of(status));
    if verdict.place {
        if let Some(written) = &report.written {
            if let Err(fault) = placing::place(&written.real, &written.text, &run_id) {
                let cwd = crate::lexical_absolute(Path::new("."));
                say_fault(&cwd, report.owed.as_deref().unwrap_or(""), &fault);
                verdict.code = RED;
            }
        }
    }
    if let Some(line) = &verdict.line {
        refusal::say_own(line);
    }
    exit(verdict.code)
}

#[cfg(test)]
mod tests;
