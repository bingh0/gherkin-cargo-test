//! Files that two runs hold at once: what the placing of the manifest
//! (src/placing.rs) and the run's file (src/supervise.rs) rest on.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use crate::paths::{link_to_file, link_to_folder};
use crate::roles::play_as;
use crate::{word, Ask};

/// The ways the runner holds a file open.
const HOLDS: [(&str, &str); 3] = [
    ("read", "open for reading"),
    ("append", "open for reading and appending (the copy)"),
    (
        "both",
        "open twice: for reading and writing (the supervisor) and for appending (the copy)",
    ),
];

fn hold(how: &str, path: &Path) -> Vec<File> {
    let open = |o: &mut OpenOptions| o.read(true).open(path).expect("open the held file");
    match how {
        "read" => vec![open(&mut OpenOptions::new())],
        "append" => vec![open(OpenOptions::new().append(true))],
        _ => vec![
            open(OpenOptions::new().write(true)),
            open(OpenOptions::new().append(true)),
        ],
    }
}

fn new_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

fn make(path: &Path, text: &str) {
    fs::write(path, text).expect("write a file of the probe");
}

fn text_of(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| format!("<{}>", word(&e)))
}

fn listed(path: &Path) -> bool {
    fs::read_dir(path.parent().expect("a folder")).is_ok_and(|d| {
        d.flatten()
            .any(|e| Some(e.file_name().as_os_str()) == path.file_name())
    })
}

pub fn files(ask: &Ask) {
    for (how, held) in HOLDS {
        ask.part(|a| remove_held(a, how, held));
    }
    for (how, held) in HOLDS {
        ask.part(|a| rename_held(a, how, held));
    }
    ask.part(held_by_another_process);
    ask.part(shared_with_nobody);
    ask.part(removed_when_closed);
    ask.part(times);
    ask.part(links);
    ask.part(odd_targets);
    ask.part(lines_of_many_threads);
    ask.part(remove_by_many);
    ask.part(rename_race);
    ask.part(placing_race);
}

/// Remove a file while it is open, then look at its name.
fn remove_held(ask: &Ask, how: &str, held: &str) {
    let dir = ask.folder(&format!("remove-{how}"));
    let file = dir.join("held.run");
    make(&file, "first\n");
    let mut handles = hold(how, &file);
    let id = |what: &str| format!("removed-{how}.{what}");
    ask.told(
        &id("remove"),
        &format!("remove a file that is {held}"),
        &fs::remove_file(&file),
    );
    ask.told_as(
        &id("metadata"),
        "then, still open: its metadata by name",
        &fs::symlink_metadata(&file),
        |_| "it is still there".to_string(),
    );
    ask.say(
        &id("listed"),
        "then: does its folder list it",
        listed(&file).to_string(),
    );
    ask.told_as(
        &id("open"),
        "then: open it by name",
        &File::open(&file),
        |_| "opened".to_string(),
    );
    let child = play_as("open").arg(&file).output();
    ask.told_as(
        &id("open-in-child"),
        "then: a child process opens it by name",
        &child,
        |out| String::from_utf8_lossy(&out.stdout).trim().to_string(),
    );
    ask.told(
        &id("remove-again"),
        "then: remove it a second time",
        &fs::remove_file(&file),
    );
    let new = new_file(&file).map(drop);
    ask.told(&id("new"), "then: make a new file under the name", &new);
    let last = handles.last_mut().expect("a handle");
    let written = if how == "read" {
        Ok(())
    } else {
        last.write_all(b"second\n")
    };
    let mut text = String::new();
    let first = &mut handles[0];
    let read = written
        .and_then(|()| first.seek(SeekFrom::Start(0)))
        .and_then(|_| first.read_to_string(&mut text));
    ask.told_as(
        &id("through-handles"),
        "then: write through the last handle (where it can) and read all through the first",
        &read,
        |_| format!("read {text:?}"),
    );
    ask.told(
        &id("set-time"),
        "then: set the file's time through the first handle",
        &handles[0].set_modified(SystemTime::now()),
    );
    drop(handles);
    ask.say(
        &id("closed"),
        "then, every handle closed: is the old file gone (a new one may stand there)",
        match (file.exists(), &new) {
            (false, _) => "gone".to_string(),
            (true, Ok(())) => "the new one stands there".to_string(),
            (true, Err(_)) => "THE OLD ONE IS STILL THERE".to_string(),
        },
    );
}

fn rename_held(ask: &Ask, how: &str, held: &str) {
    let dir = ask.folder(&format!("rename-{how}"));
    let (from, to) = (dir.join("from"), dir.join("to"));
    make(&from, "new");
    make(&to, "old");
    let handles = hold(how, &to);
    let result = fs::rename(&from, &to);
    ask.told_as(
        &format!("rename-over-{how}"),
        &format!("rename a file over one that is {held}"),
        &result,
        |()| {
            let mut old = String::new();
            let _ = (&handles[0]).read_to_string(&mut old);
            format!(
                "ok; the name holds {:?}, the open handle still reads {old:?}",
                text_of(&to)
            )
        },
    );
    drop(handles);
    let (own, moved) = (dir.join("own"), dir.join("moved"));
    make(&own, "own");
    let handles = hold(how, &own);
    ask.told(
        &format!("rename-of-{how}"),
        &format!("rename a file that is itself {held}"),
        &fs::rename(&own, &moved),
    );
    drop(handles);
    let (new, gone) = (dir.join("new"), dir.join("gone"));
    make(&new, "new");
    make(&gone, "old");
    let handles = hold(how, &gone);
    let removed = fs::remove_file(&gone);
    let result = fs::rename(&new, &gone);
    ask.told_as(
        &format!("rename-over-removed-{how}"),
        &format!("rename over a file that is removed and still {held}"),
        &removed.and(result),
        |()| format!("ok; the name holds {:?}", text_of(&gone)),
    );
    drop(handles);
}

fn held_by_another_process(ask: &Ask) {
    let dir = ask.folder("other-process");
    let held = |name: &str| -> io::Result<(PathBuf, std::process::Child)> {
        let file = dir.join(name);
        make(&file, "old");
        let mut child = play_as("hold")
            .arg(&file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut ready = [0; 5];
        child
            .stdout
            .as_mut()
            .expect("piped")
            .read_exact(&mut ready)?;
        Ok((file, child))
    };
    let let_go = |mut child: std::process::Child| {
        drop(child.stdin.take());
        let _ = child.wait();
    };
    match held("removed") {
        Ok((file, child)) => {
            ask.told(
                "process-holds.remove",
                "remove a file another process has open for reading",
                &fs::remove_file(&file),
            );
            ask.told_as(
                "process-holds.open",
                "then: open it by name",
                &File::open(&file),
                |_| "opened".to_string(),
            );
            let_go(child);
            ask.say(
                "process-holds.closed",
                "then, the other process ended: is it gone",
                (!file.exists()).to_string(),
            );
        }
        Err(e) => ask.told(
            "process-holds.remove",
            "hold a file in a child",
            &Err::<(), _>(e),
        ),
    }
    if let Ok((file, child)) = held("replaced") {
        let new = dir.join("new");
        make(&new, "new");
        ask.told(
            "process-holds.rename-over",
            "rename over a file another process has open for reading",
            &fs::rename(&new, &file),
        );
        let_go(child);
    }
}

/// A program that shares its file with nobody, as an editor or a scanner may.
#[cfg(windows)]
fn shared_with_nobody(ask: &Ask) {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = ask.folder("not-shared");
    let (file, new) = (dir.join("held"), dir.join("new"));
    make(&file, "old");
    make(&new, "new");
    let handle = OpenOptions::new().read(true).share_mode(0).open(&file);
    ask.told("not-shared.hold", "hold a file with no sharing", &handle);
    ask.told(
        "not-shared.open",
        "then: open it for reading",
        &File::open(&file),
    );
    ask.told(
        "not-shared.rename-over",
        "then: rename over it",
        &fs::rename(&new, &file),
    );
    ask.told(
        "not-shared.remove",
        "then: remove it",
        &fs::remove_file(&file),
    );
}

#[cfg(not(windows))]
fn shared_with_nobody(ask: &Ask) {
    ask.not_asked(
        "not-shared",
        "a file another program shares with nobody",
        "an open file is always shared on this system",
    );
}

/// The other way Windows has to remove a file: opened to be deleted when it is
/// closed, for nobody else (0) or for everybody (7), as `fs::remove_file` opens it.
#[cfg(windows)]
fn removed_when_closed(ask: &Ask) {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let open = |path: &Path, share: u32| {
        OpenOptions::new()
            .access_mode(DELETE)
            .share_mode(share)
            .custom_flags(DELETE_ON_CLOSE)
            .open(path)
    };
    let dir = ask.folder("on-close");
    let free = dir.join("free");
    make(&free, "x");
    let result = open(&free, 0).map(drop);
    ask.told_as(
        "on-close.free",
        "open a file nobody holds, for nobody else, to be deleted on close, and close it",
        &result,
        |()| format!("ok; it is gone: {}", !free.exists()),
    );
    let held = dir.join("held");
    make(&held, "x");
    let reader = File::open(&held);
    ask.told(
        "on-close.held",
        "the same while the file is open for reading",
        &open(&held, 0),
    );
    drop(reader);
    for (id, share, who) in [
        ("on-close.renamed-shared", 7, "everybody"),
        ("on-close.renamed-alone", 0, "nobody else"),
    ] {
        let (leftover, target) = (dir.join("leftover"), dir.join(format!("m{share}")));
        make(&leftover, "new");
        make(&target, "old");
        let removing = open(&leftover, share);
        let renamed = fs::rename(&leftover, &target);
        drop(removing);
        ask.say(
            id,
            &format!("a file opened to be deleted, for {who}, is renamed over another, then closed: what the target holds"),
            format!(
                "rename: {}; then the target holds {:?}",
                renamed.map_or_else(|e| word(&e), |()| "ok".to_string()),
                text_of(&target)
            ),
        );
    }
    // A scanner that looks at every new file shows itself here.
    let errors = Tally::default();
    for i in 0..100 {
        let file = dir.join(format!("new{i}"));
        make(&file, "{\"run-manifest\":1}\n");
        errors.note("open", open(&file, 0));
    }
    ask.say(
        "on-close.new-files",
        "the same for 100 files just written: how often somebody else holds one",
        errors.text(),
    );
}

#[cfg(not(windows))]
fn removed_when_closed(ask: &Ask) {
    ask.not_asked(
        "on-close",
        "a file opened to be deleted when it is closed",
        "this system removes a name at once",
    );
}

fn times(ask: &Ask) {
    let dir = ask.folder("times");
    // `waiting` in src/supervise.rs calls a file fresh by its age.
    let mut ahead = 0;
    let mut most = Duration::ZERO;
    for i in 0..50 {
        let file = dir.join(format!("t{i}"));
        make(&file, "x");
        let at = fs::metadata(&file).and_then(|m| m.modified());
        match at.expect("a time").elapsed() {
            Ok(age) => most = most.max(age),
            Err(e) => {
                ahead += 1;
                most = most.max(e.duration());
            }
        }
    }
    ask.say(
        "new-file-time",
        "50 new files: how far their time is from the clock, and how many are ahead of it",
        format!("at most {most:?}; {ahead} ahead"),
    );
    let file = dir.join("t0");
    let set = SystemTime::now() - Duration::from_secs(100);
    let result = File::open(&file).and_then(|f| f.set_modified(set));
    ask.told(
        "set-time-read-only-handle",
        "set a file's time through a handle opened for reading only",
        &result,
    );
    let result = OpenOptions::new()
        .write(true)
        .open(&file)
        .and_then(|f| f.set_modified(set))
        .and_then(|()| fs::metadata(&file)?.modified());
    ask.told_as(
        "set-time",
        "set a file's time through a handle opened for writing, and read it back",
        &result,
        |at| {
            let off = at
                .duration_since(set)
                .unwrap_or_else(|early| early.duration());
            format!("off by {off:?}")
        },
    );
}

fn links(ask: &Ask) {
    let dir = ask.folder("links");
    let (file, link) = (dir.join("target"), dir.join("link"));
    make(&file, "old");
    let made = link_to_file(&file, &link);
    ask.told("link-file", "make a link to a file", &made);
    if made.is_ok() {
        ask.told_as(
            "link-file.resolve",
            "resolve it",
            &fs::canonicalize(&link),
            |p| p.display().to_string(),
        );
        let new = dir.join("new");
        make(&new, "new");
        let result = fs::rename(&new, &link);
        ask.told_as(
            "rename-over-link",
            "rename a file over the link",
            &result,
            |()| {
                format!(
                    "ok; the link is still a link: {}; its target holds {:?}",
                    fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()),
                    text_of(&file)
                )
            },
        );
    }
    let dangling = dir.join("dangling");
    if link_to_file(&dir.join("nothing"), &dangling).is_ok() {
        ask.told(
            "link-dangling.resolve",
            "resolve a link to nothing (src/placing.rs reads NotFound)",
            &fs::canonicalize(&dangling),
        );
        ask.told_as(
            "link-dangling.read",
            "read where it points",
            &fs::read_link(&dangling),
            |p| p.display().to_string(),
        );
    }
    let folder = dir.join("folder");
    fs::create_dir(&folder).expect("make a folder");
    make(&folder.join("m"), "x");
    let link = dir.join("folder-link");
    ask.told(
        "link-folder",
        "make a link to a folder",
        &link_to_folder(&folder, &link),
    );
    ask.told_as(
        "link-folder.resolve",
        "resolve a file reached through it",
        &fs::canonicalize(link.join("m")),
        |p| p.display().to_string(),
    );
}

fn odd_targets(ask: &Ask) {
    let dir = ask.folder("odd-targets");
    let folder = dir.join("folder");
    fs::create_dir(&folder).expect("make a folder");
    let file = dir.join("file");
    make(&file, "x");
    let read = File::open(&folder).and_then(|mut f| f.read_to_end(&mut Vec::new()));
    ask.told("folder.read", "open a folder as a file and read it", &read);
    ask.told(
        "folder.remove-file",
        "remove_file of a folder",
        &fs::remove_file(&folder),
    );
    ask.told(
        "folder.rename-over",
        "rename a file over an empty folder",
        &fs::rename(&file, &folder),
    );
    let file = dir.join("plain");
    make(&file, "x");
    ask.told(
        "below-file",
        "write a file below a path that is a file",
        &fs::write(file.join("m"), "x"),
    );
    ask.told(
        "below-nothing",
        "write a file in a folder that is not there",
        &fs::write(dir.join("no").join("m"), "x"),
    );
    let mut fixed = fs::metadata(&file).expect("metadata").permissions();
    fixed.set_readonly(true);
    fs::set_permissions(&file, fixed.clone()).expect("make it read-only");
    let new = dir.join("new");
    make(&new, "new");
    ask.told(
        "read-only.rename-over",
        "rename over a file marked read-only",
        &fs::rename(&new, &file),
    );
    make(&new, "new");
    fs::set_permissions(&new, fixed).expect("make it read-only");
    ask.told(
        "read-only.remove",
        "remove a file marked read-only",
        &fs::remove_file(&new),
    );
    let folder = dir.join("emptied");
    fs::create_dir(&folder).expect("make a folder");
    make(&folder.join("held"), "x");
    let handles = hold("both", &folder.join("held"));
    ask.told(
        "remove-folder-of-open-file",
        "remove a folder (remove_dir_all) while a file in it is open",
        &fs::remove_dir_all(&folder),
    );
    drop(handles);
    ask.say(
        "remove-folder-of-open-file.closed",
        "then, the file closed: is the folder gone",
        (!folder.exists()).to_string(),
    );
}

/// The copy reports from many threads through one handle.
fn lines_of_many_threads(ask: &Ask) {
    let path = ask.folder("lines").join("reports");
    make(&path, "");
    let file = OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open the reports");
    std::thread::scope(|s| {
        for t in 0..6 {
            let file = &file;
            s.spawn(move || {
                for i in 0..500 {
                    let mut file = file;
                    let _ = file.write_all(format!("start {t} {i} a scenario\n").as_bytes());
                }
            });
        }
    });
    let text = text_of(&path);
    let whole = text
        .lines()
        .filter(|l| l.starts_with("start ") && l.ends_with(" a scenario") && l.len() < 26)
        .count();
    ask.say(
        "append-threads",
        "six threads append 500 lines each through one handle: how many are whole",
        format!("{whole} of 3000 ({} lines in all)", text.lines().count()),
    );
}

/// Counts of what happened, by one word.
#[derive(Default)]
struct Tally(Mutex<BTreeMap<String, u64>>);

impl Tally {
    fn add(&self, what: impl Into<String>) {
        *self
            .0
            .lock()
            .expect("the tally")
            .entry(what.into())
            .or_default() += 1;
    }

    /// Count the error of a step, if it is one.
    fn note<T>(&self, step: &str, result: io::Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(e) => {
                self.add(format!("{step}: {}", word(&e)));
                None
            }
        }
    }

    fn text(&self) -> String {
        let all = self.0.lock().expect("the tally");
        if all.is_empty() {
            return "no error".to_string();
        }
        all.iter()
            .map(|(what, n)| format!("{n} x {what}"))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// "Removing a name succeeds for one process only": how a copy knows it is one.
fn remove_by_many(ask: &Ask) {
    let dir = ask.folder("remove-race");
    let (tally, won) = (Tally::default(), Tally::default());
    for i in 0..200 {
        let file = dir.join(format!("f{i}"));
        make(&file, "x");
        let meet = std::sync::Barrier::new(6);
        let removed = AtomicU64::new(0);
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| {
                    let handle = OpenOptions::new().read(true).append(true).open(&file);
                    meet.wait();
                    if tally.note("remove", fs::remove_file(&file)).is_some() {
                        removed.fetch_add(1, Ordering::Relaxed);
                    }
                    drop(handle);
                });
            }
        });
        won.add(format!("{} removed it", removed.load(Ordering::Relaxed)));
    }
    ask.say(
        "remove-race.winners",
        "six threads hold and remove one file, 200 times: how many of the six succeeded",
        won.text(),
    );
    ask.say("remove-race.errors", "the others' answers", tally.text());
}

/// Rename until it succeeds, as `rename_whole` in src/placing.rs does on
/// Windows, with no doubling: how long is the wait really?
fn rename_patiently(from: &Path, to: &Path, longest: &Mutex<Duration>) -> io::Result<()> {
    let began = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() != io::ErrorKind::NotFound && began.elapsed().as_secs() < 5 => {
                std::thread::sleep(Duration::from_millis(1));
            }
            end => {
                let mut longest = longest.lock().expect("the longest wait");
                *longest = longest.max(began.elapsed());
                return end;
            }
        }
    }
}

const RACE_ENDS: Duration = Duration::from_secs(40);

/// Six threads write a file whole and rename it onto one name, and a reader
/// reads that name all the time.
fn rename_race(ask: &Ask) {
    let dir = ask.folder("rename-race");
    let to = dir.join("m.ndjson");
    let text = "{\"file\":\"x\"}\n".repeat(5_000);
    make(&to, &text);
    let (tally, reads) = (Tally::default(), Tally::default());
    let (longest, renamed) = (Mutex::new(Duration::ZERO), AtomicU64::new(0));
    let over = AtomicBool::new(false);
    let began = Instant::now();
    std::thread::scope(|s| {
        let writers: Vec<_> = (0..6)
            .map(|t| {
                let (dir, to, text) = (&dir, &to, &text);
                let (tally, longest, renamed) = (&tally, &longest, &renamed);
                s.spawn(move || {
                    for i in 0..200 {
                        if began.elapsed() > RACE_ENDS {
                            tally.add("not tried: the time was over");
                            continue;
                        }
                        let from = dir.join(format!("t{t}-{i}"));
                        if tally.note("write", fs::write(&from, text)).is_none() {
                            continue;
                        }
                        if tally.note("rename", fs::rename(&from, to)).is_some()
                            || tally
                                .note(
                                    "rename, tried again for 5 s",
                                    rename_patiently(&from, to, longest),
                                )
                                .is_some()
                        {
                            renamed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        s.spawn(|| {
            while !over.load(Ordering::Relaxed) {
                match reads.note("read", fs::read_to_string(&to)) {
                    Some(t) if t != text => reads.add("A FRAGMENT"),
                    Some(_) => reads.add("whole"),
                    None => {}
                }
            }
        });
        for writer in writers {
            let _ = writer.join();
        }
        over.store(true, Ordering::Relaxed);
    });
    ask.say(
        "rename-race.writers",
        "six threads write a file and rename it onto one name, 200 times each: every error",
        format!(
            "{} of 1200 renamed; {}; the longest retry took {:?}; all in {:?}",
            renamed.load(Ordering::Relaxed),
            tally.text(),
            longest.lock().expect("the longest wait"),
            began.elapsed()
        ),
    );
    ask.say(
        "rename-race.reader",
        "a reader of that name meanwhile: what each read gave",
        reads.text(),
    );
}

/// The steps of src/placing.rs in their order, each tried once and its error
/// counted, by six runs of one manifest at once.
fn placing_race(ask: &Ask) {
    let dir = ask.folder("placing-race");
    let (real, pending) = (dir.join("m.ndjson"), dir.join("m.ndjson.pending"));
    let text = "{\"run-manifest\":1}\n".repeat(2_000);
    let tally = Tally::default();
    let began = Instant::now();
    let head = |path: &Path| -> io::Result<String> {
        let mut head = String::new();
        File::open(path)?.take(256).read_to_string(&mut head)?;
        Ok(head)
    };
    // The two looks at the pending name (`pending_state`).
    let look = |when: &str| {
        match fs::symlink_metadata(&pending) {
            Ok(_) => tally.note(&format!("open the pending file {when}"), head(&pending)),
            Err(e) => tally.note(
                &format!("metadata of the pending file {when}"),
                Err::<String, _>(e),
            ),
        };
    };
    let write = |what: &str, to: &Path, own: &Path| {
        let written = new_file(own).and_then(|mut f| f.write_all(text.as_bytes()));
        if tally
            .note(&format!("write the transient file of {what}"), written)
            .is_some()
        {
            tally.note(&format!("rename it to {what}"), fs::rename(own, to));
            // What a failed rename left.
            let _ = fs::remove_file(own);
        }
    };
    std::thread::scope(|s| {
        for t in 0..6 {
            let (dir, real, pending, tally) = (&dir, &real, &pending, &tally);
            let (look, write, head) = (&look, &write, &head);
            s.spawn(move || {
                for i in 0..200 {
                    if began.elapsed() > RACE_ENDS {
                        tally.add("not tried: the time was over");
                        continue;
                    }
                    let own = dir.join(format!("m.ndjson.pending.{t}-{i}"));
                    look("before");
                    // `clear_leftovers`: every transient file, also a live run's.
                    let Some(entries) = tally.note("list the folder", fs::read_dir(dir)) else {
                        continue;
                    };
                    for entry in entries {
                        let Some(entry) = tally.note("list an entry", entry) else {
                            continue;
                        };
                        let name = entry.file_name();
                        if !name.to_string_lossy().starts_with("m.ndjson.pending.") {
                            continue;
                        }
                        let path = entry.path();
                        if tally
                            .note("clear: metadata", fs::symlink_metadata(&path))
                            .is_some()
                            && tally.note("clear: open", head(&path)).is_some()
                        {
                            tally.note("clear: remove", fs::remove_file(&path));
                        }
                    }
                    write("the pending name", pending, &own);
                    write("the manifest", real, &own);
                    look("after");
                    tally.note("remove the pending file", fs::remove_file(pending));
                }
            });
        }
    });
    ask.say(
        "placing-race",
        "the runner's own steps, six runs of one manifest 200 times each, nothing tried again: every error (NotFound is another run's doing, on every system)",
        format!("{}; all in {:?}", tally.text(), began.elapsed()),
    );
    let mut left: Vec<_> = fs::read_dir(&dir)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    left.sort();
    ask.say(
        "placing-race.left",
        "what stands in the folder at the end",
        format!(
            "{} files: {:?}",
            left.len(),
            left.iter().take(5).collect::<Vec<_>>()
        ),
    );
}
