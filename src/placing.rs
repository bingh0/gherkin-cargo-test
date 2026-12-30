//! Placing a run manifest (D21, D62, D132): the pending file, its first line
//! (part A5 of the names proposal), and the move into the real place.
//!
//! The sequence is the JavaScript runner's, split between two processes as it
//! is there for Bun (working assumption 3 of scope/0.13/FIVE-QUESTIONS.md,
//! accepted by the owner and not a ruling):
//!
//!   1. The supervised COPY writes `M.pending` whole: under the transient name
//!      first, then a rename (`write_pending`).
//!   2. The SUPERVISOR, when it has judged how the copy ended, writes the
//!      manifest's bytes whole under the transient name and renames them over
//!      `M`; then it removes `M.pending` if that still carries this run's id
//!      (`place`). It holds the bytes in memory (the copy reported them), so
//!      another run that replaced `M.pending` in between spoils nothing.
//!
//! The transient name is `M.pending.<run id>`, this run's alone. A kill
//! leaves at most a transient file, which a later full run clears once it is
//! old (D132 as amended on 2026-12-24), and
//! `M.pending` as the record of what the run saw. Nothing here removes,
//! truncates or writes into `M` itself: `M` changes only by the rename of a
//! whole file over it.
//!
//! Two runs of one manifest at once are both green. On Windows a call on a
//! file that the other run has open, or is replacing or removing, is refused:
//! the calls on the files both use (`M`, `M.pending`) are tried again for a
//! bounded time (`when_free`), and a transient file in use is left to its run
//! (`clear_leftovers`).

use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs;
use std::hash::BuildHasher;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::sha256;

/// A run's id: a lowercase UUID v4 from the hash seed std takes from the
/// operating system (working assumption 2, not a ruling). It tells runs apart
/// and is no secret. No process id is mixed in: inside a process namespace
/// every run can have the same one.
pub(crate) fn new_run_id() -> String {
    let high = RandomState::new().hash_one(0u8);
    let low = RandomState::new().hash_one(1u8);
    let bits = (u128::from(high) << 64) | u128::from(low);
    // Version 4 and the variant bits `10`.
    let bits = (bits & !(0xf << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
    let h = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// True for the text of a run id: a lowercase UUID v4.
pub(crate) fn is_run_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            14 => b == b'4',
            19 => matches!(b, b'8' | b'9' | b'a' | b'b'),
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

const MARK_HEAD: &str = "{\"run-manifest-pending\":1,\"run\":\"";
const MARK_MIDDLE: &str = "\",\"sha256\":\"";
const MARK_TAIL: &str = "\"}\n";

/// Both kinds of transient file begin with these bytes: the pending file's
/// mark line and the manifest's version line.
const TRANSIENT_HEAD: &[u8] = b"{\"run-manifest";

/// A transient file is a leftover only when it is older than this: a younger one may
/// be the file another live run is about to rename (D132; D171 as amended on
/// 2026-12-24).
const LEFTOVER_AGE: Duration = Duration::from_secs(60);

/// Whether a file is old enough to be cleared. The age is the distance between
/// its modified time and now, either way (as `supervise::waiting` measures
/// freshness): a file dated far ahead of the clock does not stay young for
/// good. With no modified time from the system the file is cleared, as in the
/// candidate: decided by the task of the re-spin.
fn old_enough(meta: &fs::Metadata) -> bool {
    meta.modified().map_or(true, |at| {
        at.elapsed().unwrap_or_else(|ahead| ahead.duration()) > LEFTOVER_AGE
    })
}

/// The pending file's bytes for a manifest's text (part A5): the hash is of
/// the row lines only, every byte after the line feed of the version line.
pub(crate) fn pending_text(manifest: &str, run_id: &str) -> String {
    let rows = manifest.split_once('\n').map_or("", |(_, rows)| rows);
    let hash = sha256::hex(rows.as_bytes());
    format!("{MARK_HEAD}{run_id}{MARK_MIDDLE}{hash}{MARK_TAIL}{manifest}")
}

/// The run id in the runner's mark, when these first bytes of a file are one.
fn mark_run_id(head: &[u8]) -> Option<String> {
    let line = &head[..=head.iter().position(|b| *b == b'\n')?];
    let rest = std::str::from_utf8(line).ok()?.strip_prefix(MARK_HEAD)?;
    let (run, rest) = rest.split_once(MARK_MIDDLE)?;
    let hash = rest.strip_suffix(MARK_TAIL)?;
    let hash_ok = hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (hash_ok && is_run_id(run)).then(|| run.to_string())
}

/// `path` with `suffix` added to its file name.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

/// The pending file of a manifest's real place (part A5).
pub(crate) fn pending_path(real: &Path) -> PathBuf {
    with_suffix(real, ".pending")
}

fn transient_path(real: &Path, run_id: &str) -> PathBuf {
    with_suffix(&pending_path(real), &format!(".{run_id}"))
}

/// Why a manifest was not written or placed.
#[derive(Debug)]
pub(crate) enum Fault {
    /// The file under the pending name is not the runner's.
    Foreign(PathBuf),
    /// The copy wrote the pending file and cannot report it to its supervisor:
    /// what the system said (`copy-report-failed`, not a fault of the
    /// manifest's place).
    Report(String),
    /// What the file system said, naming the file.
    Io(String),
    /// The manifest IS in its place; the run's own pending file could not be
    /// removed. What the file system said, naming that file.
    PendingLeft(String),
}

fn io_fault(what: &str, path: &Path) -> impl Fn(std::io::Error) -> Fault {
    let text = format!("cannot {what} {}", path.display());
    move |e| Fault::Io(format!("{text}: {e}"))
}

/// What sits under a manifest's pending name.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pending {
    Nothing,
    /// The runner's pending file, with its run id.
    Ours(String),
    /// Anything else: a file without the mark, a folder, a link (never
    /// followed).
    Foreign,
}

/// The first bytes of a file, enough for the mark line.
fn file_head(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::new();
    fs::File::open(path)?.take(256).read_to_end(&mut head)?;
    Ok(head)
}

pub(crate) fn pending_state(real: &Path) -> Result<Pending, Fault> {
    let path = pending_path(real);
    when_free(|| pending_look(&path)).map_err(io_fault("read", &path))
}

/// One look at the pending file.
fn pending_look(path: &Path) -> std::io::Result<Pending> {
    let look = fs::symlink_metadata(path).and_then(|meta| {
        Ok(if meta.is_file() {
            mark_run_id(&file_head(path)?).map_or(Pending::Foreign, Pending::Ours)
        } else {
            Pending::Foreign
        })
    });
    match look {
        // Nothing there; or (two runs at once) another run removed its pending
        // file between the two calls.
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Pending::Nothing),
        other => other,
    }
}

/// Remove a leftover by its name.
#[cfg(not(windows))]
fn remove_leftover(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path)
}

/// Remove a leftover, and only while nobody else has it open. On Windows a
/// removal is of the file that was opened, whatever its name is by then: with
/// `fs::remove_file`, which lets others rename the file in between, a live
/// run could move this very file into the manifest's place just before it is
/// removed, and the manifest would be gone. So the file is opened for nobody
/// else and goes when it is closed. Run in CI only.
#[cfg(windows)]
fn remove_leftover(path: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    fs::OpenOptions::new()
        .access_mode(DELETE)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
        .map(drop)
}

/// Clear the transient files an earlier run of this manifest left (D132): a
/// name that is the pending file's name, a dot and a run id, holding a regular
/// file that is old (`old_enough`) and whose bytes are empty or begin as the
/// runner's transient files begin (the sibling's rule: name and first bytes
/// together, so that a file cut short while it was written is still
/// recognised). Every other file, the
/// pending file included, is left as it is. So is a leftover that is in use
/// (`in_use`): it is a live run's, or another run is clearing it at this
/// instant; and a younger one, which may be the file a live run is about to
/// rename (D132 as amended on 2026-12-24). A later run clears it if it is still
/// there.
fn clear_leftovers(real: &Path) -> Result<(), Fault> {
    let pending = pending_path(real);
    let (Some(folder), Some(name)) = (pending.parent(), pending.file_name()) else {
        return Ok(());
    };
    let mut prefix = name.to_os_string();
    prefix.push(".");
    for entry in fs::read_dir(folder).map_err(io_fault("read the folder", folder))? {
        let entry = entry.map_err(io_fault("read the folder", folder))?;
        // The names as they are: one that is not Unicode has no text.
        let own = entry
            .file_name()
            .as_encoded_bytes()
            .strip_prefix(prefix.as_encoded_bytes())
            .and_then(|id| std::str::from_utf8(id).ok())
            .is_some_and(is_run_id);
        if !own {
            continue;
        }
        let path = entry.path();
        let cleared = fs::symlink_metadata(&path).and_then(|meta| {
            if !meta.is_file() || !old_enough(&meta) {
                return Ok(());
            }
            let mut head = file_head(&path)?;
            head.truncate(TRANSIENT_HEAD.len());
            if TRANSIENT_HEAD.starts_with(&head) {
                remove_leftover(&path)?;
            }
            Ok(())
        });
        match cleared {
            // Another run cleared it first, or placed it (two runs at once).
            Err(e) if e.kind() == ErrorKind::NotFound || in_use(&e) => {}
            other => other.map_err(io_fault("clear", &path))?,
        }
    }
    Ok(())
}

/// Whether an answer of the file system says that another process has the file
/// in use, or is removing or replacing it at this instant. Only Windows gives
/// such an answer: elsewhere an "access denied" is a true fault (D171).
fn in_use(e: &std::io::Error) -> bool {
    // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
    const IN_USE: [i32; 3] = [5, 32, 33];
    #[cfg(all(test, unix))]
    if tests::staged_in_use(e) {
        return true;
    }
    cfg!(windows) && e.raw_os_error().is_some_and(|c| IN_USE.contains(&c))
}

/// How long a call that finds its file in use is tried again (D171).
const IN_USE_BOUND: Duration = Duration::from_secs(2);

/// One call on a file that another run of the same manifest may have in use:
/// tried again while it is (`in_use`), after 10 ms, then after twice the wait
/// before, for about 2 s in all; then its last error is the answer. Any other
/// error is the answer at once.
fn when_free<T>(mut call: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let began = Instant::now();
    let mut wait = Duration::from_millis(10);
    loop {
        let e = match call() {
            Ok(done) => return Ok(done),
            Err(e) => e,
        };
        let left = IN_USE_BOUND.saturating_sub(began.elapsed());
        if !in_use(&e) || left.is_zero() {
            return Err(e);
        }
        std::thread::sleep(wait.min(left));
        wait *= 2;
    }
}

/// The one rename of a whole file onto its final name. Windows refuses it
/// while another process has either file in use (D171).
fn rename_whole(from: &Path, to: &Path) -> std::io::Result<()> {
    when_free(|| fs::rename(from, to))
}

/// Write `text` whole under the run's transient name and rename it over
/// `target`. The transient file is removed when the write or the rename fails.
/// "Not found" on the rename is a fault at once, like every other (D171 as
/// amended on 2026-12-24).
fn write_whole(target: &Path, text: &str, transient: &Path) -> Result<(), Fault> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(transient)
        .map_err(io_fault("write", transient))?;
    if let Err(e) = file.write_all(text.as_bytes()) {
        // Closed first: Windows can keep the name of a file that is still open.
        drop(file);
        let _ = fs::remove_file(transient);
        return Err(io_fault("write", transient)(e));
    }
    drop(file);
    rename_whole(transient, target).map_err(|e| {
        let _ = fs::remove_file(transient);
        io_fault("move the finished file to", target)(e)
    })
}

/// The real place of a manifest: a path that is a symbolic link is placed at
/// the link's target and the link is kept, as the straight write of 0.12.0
/// did, whether the target exists yet or not (the sibling's rule). The pending
/// and transient files then sit beside the target, so a rename never crosses
/// a file system.
pub(crate) fn real_place(manifest: &Path) -> Result<PathBuf, Fault> {
    let mut place = crate::lexical_absolute(manifest);
    // A chain of links that never ends is the system's own error (a link that
    // exists is resolved by it); the bound stops a chain of dangling ones.
    for _ in 0..40 {
        match when_free(|| fs::symlink_metadata(&place)) {
            Ok(meta) if meta.file_type().is_symlink() => {}
            Ok(_) => return Ok(place),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(place),
            Err(e) => return Err(io_fault("read", &place)(e)),
        }
        match when_free(|| fs::canonicalize(&place)) {
            Ok(real) => return Ok(real),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(io_fault("follow the link", &place)(e)),
        }
        let target = fs::read_link(&place).map_err(io_fault("follow the link", &place))?;
        let folder = place.parent().unwrap_or(Path::new(""));
        let folder = fs::canonicalize(folder).map_err(io_fault("follow the link", &place))?;
        place = crate::lexical_absolute(&folder.join(target));
    }
    Err(Fault::Io(format!(
        "cannot follow the link {}: too many links",
        manifest.display()
    )))
}

/// Step 1, by the copy: the pending file, whole. A file under the pending
/// name that is not the runner's is never touched.
pub(crate) fn write_pending(real: &Path, manifest: &str, run_id: &str) -> Result<(), Fault> {
    if pending_state(real)? == Pending::Foreign {
        return Err(Fault::Foreign(pending_path(real)));
    }
    clear_leftovers(real)?;
    write_whole(
        &pending_path(real),
        &pending_text(manifest, run_id),
        &transient_path(real, run_id),
    )
}

/// Step 2, by the supervisor: the manifest's bytes into the real place, then
/// this run's pending file removed. Another run's pending file is left to
/// that run.
pub(crate) fn place(real: &Path, manifest: &str, run_id: &str) -> Result<(), Fault> {
    let state = pending_state(real)?;
    if state == Pending::Foreign {
        return Err(Fault::Foreign(pending_path(real)));
    }
    write_whole(real, manifest, &transient_path(real, run_id))?;
    remove_own_pending(real, run_id)
}

/// Remove the pending file if it still carries this run's id, which is asked
/// again before each try: a file that was in use may be another run's by then.
/// The pending file is shared by every run of one manifest, so this call waits
/// for a file in use, as the others on a shared file do (D171 as amended on
/// 2026-12-24).
fn remove_own_pending(real: &Path, run_id: &str) -> Result<(), Fault> {
    let pending = pending_path(real);
    let own = Pending::Ours(run_id.to_string());
    // What the last try was doing, for the reason of the fault.
    let mut doing = "look at";
    let removed = when_free(|| {
        doing = "look at";
        if pending_look(&pending)? == own {
            doing = "remove";
            fs::remove_file(&pending)?;
        }
        Ok(())
    });
    match removed {
        // Another run replaced and removed it in between.
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        other => other
            .map_err(|e| Fault::PendingLeft(format!("cannot {doing} {}: {e}", pending.display()))),
    }
}

#[cfg(test)]
mod tests;
