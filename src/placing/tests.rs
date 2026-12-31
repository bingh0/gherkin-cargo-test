use super::*;

const ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
const OTHER: &str = "11111111-2222-4333-8444-555555555555";

const MANIFEST: &str = "{\"run-manifest\":1}\n\
    {\"file\":\"counter.feature\",\"title\":\"the counter is saved\",\"status\":\"passed\"}\n\
    {\"file\":\"counter.feature\",\"title\":\"naïve \\\"café\\\" 😀\",\"status\":\"failed\"}\n";

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gct-placing-{tag}-{}", new_run_id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Date a file's last change this many seconds ago; a negative number dates
/// it ahead of the clock. A leftover's age is staged, never waited for.
fn dated(path: &Path, secs_ago: i64) {
    let span = Duration::from_secs(secs_ago.unsigned_abs());
    let now = std::time::SystemTime::now();
    let at = if secs_ago < 0 { now + span } else { now - span };
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(at).unwrap();
}

/// Past the age at which a leftover is cleared.
const OLD: i64 = 3600;

// --- A file in use ---------------------------------------------------------------
//
// Windows refuses a call on a file that another process has open without
// leave, or that is being removed or replaced at that instant. On Windows the
// tests below make that state itself. On Unix no such state exists, so they
// take the leave away by permission bits and have `in_use` read the answer
// (EACCES) as Windows' own: what the runner DOES in that state is proved there,
// and that Windows gives these answers is proved on Windows only.

#[cfg(unix)]
thread_local! {
    static STAGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// A file that is to be unreadable from the next failed try on: what another
// run does between two tries, staged there so that no timing is in it.
#[cfg(unix)]
thread_local! {
    static UNREADABLE_NEXT: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(unix)]
pub(super) fn staged_in_use(e: &std::io::Error) -> bool {
    const EACCES: i32 = 13;
    let staged = STAGED.get() && e.raw_os_error() == Some(EACCES);
    if let Some(path) = UNREADABLE_NEXT.take().filter(|_| staged) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    staged
}

/// Another process's hold on a file, until it is dropped.
struct Held {
    #[cfg(windows)]
    _file: fs::File,
    #[cfg(unix)]
    path: PathBuf,
}

impl Held {
    /// The file can be neither read nor removed.
    fn from_reading(path: &Path) -> Held {
        #[cfg(windows)]
        return Held::sharing(path, 0);
        #[cfg(unix)]
        return Held::with_mode(path, 0o000);
    }

    /// The file can be read, and neither removed nor replaced.
    fn from_removing(path: &Path) -> Held {
        // FILE_SHARE_READ
        #[cfg(windows)]
        return Held::sharing(path, 1);
        #[cfg(unix)]
        return Held::with_mode(path.parent().unwrap(), 0o500);
    }

    #[cfg(windows)]
    fn sharing(path: &Path, mode: u32) -> Held {
        use std::os::windows::fs::OpenOptionsExt;
        let mut how = fs::OpenOptions::new();
        let _file = how.read(true).share_mode(mode).open(path).unwrap();
        Held { _file }
    }

    #[cfg(unix)]
    fn with_mode(path: &Path, mode: u32) -> Held {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        STAGED.set(true);
        Held {
            path: path.to_path_buf(),
        }
    }

    /// Let go after a moment, on another thread.
    fn for_a_moment(self) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(self);
        });
    }
}

#[cfg(unix)]
impl Drop for Held {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o700));
    }
}

/// A leftover that is in use is another live run's: it is left, the run goes
/// on, and a later run clears it when it is free.
#[test]
fn a_leftover_that_is_in_use_is_left_to_a_later_run() {
    let dir = folder("in-use");
    let real = dir.join("m.ndjson");
    let left = transient_path(&real, OTHER);
    fs::write(&left, pending_text(MANIFEST, OTHER)).unwrap();
    dated(&left, OLD);
    let held = Held::from_reading(&left);
    write_pending(&real, MANIFEST, ID).unwrap();
    assert!(left.exists());
    drop(held);
    let held = Held::from_removing(&left);
    clear_leftovers(&real).unwrap();
    assert!(left.exists());
    drop(held);
    write_pending(&real, MANIFEST, ID).unwrap();
    assert_eq!(names(&dir), ["m.ndjson.pending"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// The file a live run is writing at this instant is left too. That run opens
/// it as `write_whole` does, which lets others remove it: `fs::remove_file`
/// in the place of the Windows `remove_leftover` takes it away, and this test
/// is then red. Only Windows can show that; Linux only compiles it.
#[cfg(windows)]
#[test]
fn a_file_a_live_run_is_writing_is_left_to_it() {
    let dir = folder("writing");
    let real = dir.join("m.ndjson");
    let theirs = transient_path(&real, OTHER);
    let mut how = fs::OpenOptions::new();
    let mut file = how.write(true).create_new(true).open(&theirs).unwrap();
    file.write_all(TRANSIENT_HEAD).unwrap();
    // Old, so that only its being in use keeps it.
    let old = std::time::SystemTime::now() - Duration::from_secs(OLD.unsigned_abs());
    file.set_modified(old).unwrap();
    clear_leftovers(&real).unwrap();
    assert!(theirs.exists());
    drop(file);
    fs::remove_dir_all(&dir).unwrap();
}

/// The calls of the sequence on a file that all runs share wait until it is
/// free: the look at the pending file, its removal, and the rename.
#[test]
fn a_file_in_use_for_a_moment_is_waited_for() {
    let dir = folder("moment");
    let real = dir.join("m.ndjson");
    let pending = pending_path(&real);
    write_pending(&real, MANIFEST, ID).unwrap();
    Held::from_reading(&pending).for_a_moment();
    let state = pending_state(&real).unwrap();
    assert_eq!(state, Pending::Ours(ID.to_string()));
    Held::from_removing(&pending).for_a_moment();
    remove_own_pending(&real, ID).unwrap();
    assert!(!pending.exists());
    fs::write(&real, "older").unwrap();
    let whole = transient_path(&real, ID);
    fs::write(&whole, MANIFEST).unwrap();
    Held::from_removing(&real).for_a_moment();
    rename_whole(&whole, &real).unwrap();
    assert_eq!(fs::read_to_string(&real).unwrap(), MANIFEST);
    assert_eq!(names(&dir), ["m.ndjson"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// A file that stays in use is a fault that names it, after the bound.
#[test]
fn a_file_that_stays_in_use_is_a_fault_after_the_bound() {
    let dir = folder("stays");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    let held = Held::from_reading(&pending_path(&real));
    let began = Instant::now();
    let Err(Fault::Io(text)) = place(&real, MANIFEST, ID) else {
        panic!("a pending file that cannot be read must fail");
    };
    assert!(began.elapsed() >= IN_USE_BOUND, "{:?}", began.elapsed());
    assert!(text.contains("m.ndjson.pending"), "{text}");
    drop(held);
    assert_eq!(names(&dir), ["m.ndjson.pending"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// The manifest is in its place and only the run's own pending file cannot be
/// removed: a fault of its own, naming the file. On Unix no state lets the
/// rename succeed and that removal fail, so the removal is asked alone.
#[test]
fn a_pending_file_that_cannot_be_removed_is_a_fault_of_its_own() {
    let dir = folder("pending-left");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    let held = Held::from_removing(&pending_path(&real));
    #[cfg(unix)]
    let fault = {
        STAGED.set(false);
        remove_own_pending(&real, ID)
    };
    #[cfg(windows)]
    let fault = place(&real, MANIFEST, ID);
    drop(held);
    let Err(Fault::PendingLeft(text)) = fault else {
        panic!("{fault:?}");
    };
    assert!(text.starts_with("cannot remove "), "{text}");
    assert!(text.contains("m.ndjson.pending: "), "{text}");
    fs::remove_dir_all(&dir).unwrap();
}

/// The same fault where the pending file cannot even be looked at: the reason
/// says so, and does not say that a removal was tried.
#[test]
fn a_pending_file_that_cannot_be_looked_at_is_named_as_that() {
    let dir = folder("pending-unread");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    let held = Held::from_reading(&pending_path(&real));
    #[cfg(unix)]
    STAGED.set(false);
    let fault = remove_own_pending(&real, ID);
    drop(held);
    let Err(Fault::PendingLeft(text)) = fault else {
        panic!("{fault:?}");
    };
    assert!(text.starts_with("cannot look at "), "{text}");
    assert!(text.contains("m.ndjson.pending: "), "{text}");
    fs::remove_dir_all(&dir).unwrap();
}

/// Each try says anew what it does: a file in use at the removal, and at every
/// later try already at the look, is a file that could not be looked at.
#[cfg(unix)]
#[test]
fn the_reason_is_that_of_the_last_try() {
    let dir = folder("pending-last-try");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    let pending = pending_path(&real);
    let held = Held::from_removing(&pending);
    UNREADABLE_NEXT.set(Some(pending.clone()));
    let fault = remove_own_pending(&real, ID);
    // Taken: a try failed, and the file was made unreadable after it.
    assert_eq!(UNREADABLE_NEXT.take(), None);
    drop(held);
    let Err(Fault::PendingLeft(text)) = fault else {
        panic!("{fault:?}");
    };
    assert!(text.starts_with("cannot look at "), "{text}");
    fs::remove_dir_all(&dir).unwrap();
}

/// On Unix the same answer is a true fault: said at once, a leftover's too.
#[cfg(unix)]
#[test]
fn on_unix_a_denied_file_is_a_fault_at_once() {
    let dir = folder("denied");
    let real = dir.join("m.ndjson");
    let left = transient_path(&real, OTHER);
    fs::write(&left, "").unwrap();
    dated(&left, OLD);
    let held = Held::from_reading(&left);
    STAGED.set(false);
    let mut asked = 0;
    let answer = when_free(|| {
        asked += 1;
        file_head(&left)
    });
    assert_eq!(answer.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(asked, 1);
    assert!(matches!(clear_leftovers(&real), Err(Fault::Io(_))));
    drop(held);
    fs::remove_dir_all(&dir).unwrap();
}

/// The bytes the sibling's own `pendingText` gave for these rows and this id
/// (run once with node on its `index.js`; the hash is node's).
#[test]
fn the_pending_file_is_the_siblings_byte_for_byte() {
    assert_eq!(
        pending_text(MANIFEST, ID),
        format!(
            "{{\"run-manifest-pending\":1,\"run\":\"{ID}\",\"sha256\":\
             \"2d806bbe083f2a74639c87e3d4c9a71fa6ce29531122745ced4e604ff287bb4a\"}}\n{MANIFEST}"
        )
    );
    // No rows: the hash of the empty string.
    assert_eq!(
        pending_text("{\"run-manifest\":1}\n", ID),
        format!(
            "{{\"run-manifest-pending\":1,\"run\":\"{ID}\",\"sha256\":\
             \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\"}}\n{{\"run-manifest\":1}}\n"
        )
    );
}

/// The sibling's pattern for the mark, its text copied from `PENDING_MARK`.
#[test]
fn every_run_id_and_mark_matches_the_siblings_pattern() {
    let mark = regex::Regex::new(
        r#"^\{"run-manifest-pending":1,"run":"([0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12})","sha256":"[0-9a-f]{64}"\}\n"#,
    )
    .unwrap();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..2000 {
        let id = new_run_id();
        assert!(is_run_id(&id), "{id}");
        let text = pending_text(MANIFEST, &id);
        let found = mark.captures(&text).expect("the sibling's pattern");
        assert_eq!(&found[1], id);
        assert_eq!(mark_run_id(text.as_bytes()).as_deref(), Some(id.as_str()));
        assert!(seen.insert(id), "an id came twice");
    }
}

#[test]
fn only_the_exact_mark_is_the_runners() {
    let good = pending_text(MANIFEST, ID);
    assert_eq!(mark_run_id(good.as_bytes()).as_deref(), Some(ID));
    let line = good.lines().next().unwrap();
    for bad in [
        String::new(),
        "scratch\n".to_string(),
        MANIFEST.to_string(),
        // No line feed: the write was cut short.
        line.to_string(),
        good.replace("pending\":1", "pending\":2"),
        good.replace(ID, &ID.to_uppercase()),
        good.replace("-469f-", "-169f-"),
        good.replace("-a165-", "-c165-"),
        good.replacen("2d806b", "2D806B", 1),
        good.replacen("2d806b", "2d806", 1),
        good.replacen(",\"sha256\"", ", \"sha256\"", 1),
        good.replacen("\"}\n", "\"} \n", 1),
        format!(" {good}"),
    ] {
        assert_eq!(mark_run_id(bad.as_bytes()), None, "{bad:?}");
    }
}

#[test]
fn a_placing_moves_the_whole_manifest_in_and_leaves_nothing_else() {
    let dir = folder("whole");
    let real = dir.join("run-manifest.ndjson");
    fs::write(&real, "older").unwrap();
    write_pending(&real, MANIFEST, ID).unwrap();
    // Between the two steps: the older manifest untouched, one pending file.
    assert_eq!(fs::read_to_string(&real).unwrap(), "older");
    assert_eq!(
        names(&dir),
        ["run-manifest.ndjson", "run-manifest.ndjson.pending"]
    );
    assert_eq!(
        fs::read_to_string(pending_path(&real)).unwrap(),
        pending_text(MANIFEST, ID)
    );
    place(&real, MANIFEST, ID).unwrap();
    assert_eq!(fs::read_to_string(&real).unwrap(), MANIFEST);
    assert_eq!(names(&dir), ["run-manifest.ndjson"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// The Rust form of the scenarios worded for Bun (manifest-integrity.feature
/// lines 195 and 220): one name on every run, and the later run's file whole.
#[test]
fn a_later_run_replaces_the_pending_file_under_the_same_name() {
    let dir = folder("later");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    let after_first = names(&dir);
    write_pending(&real, "{\"run-manifest\":1}\n", OTHER).unwrap();
    assert_eq!(names(&dir), after_first);
    let text = fs::read_to_string(pending_path(&real)).unwrap();
    assert_eq!(text, pending_text("{\"run-manifest\":1}\n", OTHER));
    fs::remove_dir_all(&dir).unwrap();
}

/// The Rust form of line 202: two manifests, two pending files, each beside
/// its own manifest's place.
#[test]
fn two_manifests_have_two_pending_files() {
    let dir = folder("names");
    let in_one_folder = [dir.join("a.ndjson"), dir.join("b.ndjson")];
    for real in &in_one_folder {
        write_pending(real, MANIFEST, ID).unwrap();
    }
    assert_eq!(names(&dir), ["a.ndjson.pending", "b.ndjson.pending"]);
    assert_eq!(
        pending_path(Path::new("features/counter/run-manifest.ndjson")),
        Path::new("features/counter/run-manifest.ndjson.pending")
    );
    fs::remove_dir_all(&dir).unwrap();
}

/// Two runs at once: each places its own bytes and leaves the other's
/// pending file to it.
#[test]
fn a_run_whose_pending_file_was_replaced_places_its_own_and_leaves_the_others() {
    let dir = folder("two");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    write_pending(&real, "{\"run-manifest\":1}\n", OTHER).unwrap();
    place(&real, MANIFEST, ID).unwrap();
    assert_eq!(fs::read_to_string(&real).unwrap(), MANIFEST);
    assert_eq!(
        pending_state(&real).unwrap(),
        Pending::Ours(OTHER.to_string())
    );
    place(&real, "{\"run-manifest\":1}\n", OTHER).unwrap();
    assert_eq!(names(&dir), ["m.ndjson"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// Many runs of one manifest at once: no run fails, and a reader never finds
/// a fragment.
#[test]
fn runs_at_once_never_fail_and_never_show_a_fragment() {
    let dir = folder("many");
    let real = dir.join("m.ndjson");
    let long = format!("{MANIFEST}{}", "{\"file\":\"x\"}\n".repeat(20_000));
    fs::write(&real, &long).unwrap();
    std::thread::scope(|s| {
        let writers: Vec<_> = (0..6)
            .map(|_| {
                s.spawn(|| {
                    for _ in 0..40 {
                        let id = new_run_id();
                        write_pending(&real, &long, &id).unwrap();
                        place(&real, &long, &id).unwrap();
                    }
                })
            })
            .collect();
        // A reader for as long as anything is written.
        // (Windows can refuse an open at the instant of a replacement: that
        // reader has read nothing, and asks again.)
        while !writers.iter().all(|w| w.is_finished()) {
            let read = when_free(|| fs::read_to_string(&real)).unwrap();
            assert!(read == long, "a fragment");
        }
    });
    assert_eq!(names(&dir), ["m.ndjson"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_is_not_the_runners_is_never_touched() {
    let dir = folder("foreign");
    let real = dir.join("m.ndjson");
    let pending = pending_path(&real);
    fs::write(&pending, "my own notes").unwrap();
    for fault in [
        write_pending(&real, MANIFEST, ID),
        place(&real, MANIFEST, ID),
    ] {
        assert!(matches!(fault, Err(Fault::Foreign(p)) if p == pending));
    }
    assert_eq!(fs::read_to_string(&pending).unwrap(), "my own notes");
    assert_eq!(names(&dir), ["m.ndjson.pending"]);
    fs::remove_file(&pending).unwrap();
    // A folder under the name.
    fs::create_dir(&pending).unwrap();
    assert_eq!(pending_state(&real).unwrap(), Pending::Foreign);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_runners_own_transient_files_are_cleared() {
    let dir = folder("leftovers");
    let real = dir.join("m.ndjson");
    let at = |suffix: &str| dir.join(format!("m.ndjson.pending.{suffix}"));
    // An earlier run's: cut short at the start, in the mark, and whole.
    let ids = [new_run_id(), new_run_id(), new_run_id()];
    fs::write(at(&ids[0]), "").unwrap();
    fs::write(at(&ids[1]), "{\"run-man").unwrap();
    fs::write(at(&ids[2]), pending_text(MANIFEST, &ids[2])).unwrap();
    // The project's own.
    let theirs = new_run_id();
    let keep = [
        (dir.join("scratch.tmp"), "scratch"),
        (at(&theirs), "not the runner's bytes"),
        (at("backup"), "{\"run-manifest\":1}\n"),
        (at(&new_run_id().to_uppercase()), "{\"run-manifest\":1}\n"),
        (
            dir.join(format!("other.ndjson.pending.{}", new_run_id())),
            "",
        ),
    ];
    for (path, text) in &keep {
        fs::write(path, text).unwrap();
        dated(path, OLD);
    }
    for id in &ids {
        dated(&at(id), OLD);
    }
    write_pending(&real, MANIFEST, ID).unwrap();
    for id in &ids {
        assert!(!at(id).exists(), "{id} was left");
    }
    for (path, text) in &keep {
        assert_eq!(fs::read_to_string(path).unwrap(), *text, "{path:?}");
    }
    assert_eq!(names(&dir).len(), keep.len() + 1);
    fs::remove_dir_all(&dir).unwrap();
}

/// Names are compared as they are, not as text: a leftover under a name that
/// is not Unicode is cleared, and a file whose name only reads the same as text
/// (U+FFFD where the odd byte is) is another manifest's. macOS makes no file
/// of such a name.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn a_leftover_under_a_name_that_is_not_unicode_is_cleared() {
    #[cfg(unix)]
    let odd: OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0xFF]);
    #[cfg(windows)]
    let odd: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0xD800]);
    let dir = folder("not-unicode");
    let mut name = OsString::from("m");
    name.push(&odd);
    let real = dir.join(name);
    let same_as_text = dir.join(real.file_name().unwrap().to_string_lossy().as_ref());
    assert_ne!(real, same_as_text);
    let left = transient_path(&real, OTHER);
    let mut no_id = with_suffix(&pending_path(&real), ".").into_os_string();
    no_id.push(&odd);
    let keep = [
        transient_path(&same_as_text, OTHER),
        with_suffix(&pending_path(&real), ".backup"),
        PathBuf::from(no_id),
    ];
    for path in keep.iter().chain([&left]) {
        fs::write(path, pending_text(MANIFEST, OTHER)).unwrap();
        dated(path, OLD);
    }
    write_pending(&real, MANIFEST, ID).unwrap();
    assert!(!left.exists(), "{left:?} was left");
    for path in &keep {
        assert!(path.exists(), "{path:?} is not this manifest's leftover");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// A leftover is cleared only when it is old: a younger file may be the one
/// another live run is about to rename. A date ahead of the clock is judged by
/// its distance too, so a dead file never stays young for good.
#[test]
fn a_leftover_is_cleared_only_when_it_is_old() {
    // The number itself: a staged date cannot come nearer to it than the run
    // takes.
    assert_eq!(LEFTOVER_AGE, Duration::from_secs(60));
    let dir = folder("age");
    let real = dir.join("m.ndjson");
    // Seconds ago, and whether the file stays.
    let table = [
        (0, true),
        (30, true),
        (-30, true),
        (55, true),
        (-55, true),
        (61, false),
        (-120, false),
        (OLD, false),
    ];
    let staged = table.map(|(secs_ago, stays)| {
        let left = transient_path(&real, &new_run_id());
        fs::write(&left, pending_text(MANIFEST, OTHER)).unwrap();
        dated(&left, secs_ago);
        (left, secs_ago, stays)
    });
    write_pending(&real, MANIFEST, ID).unwrap();
    for (left, secs_ago, stays) in staged {
        assert_eq!(left.exists(), stays, "dated {secs_ago} s ago");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_that_is_not_there_is_a_fault_naming_the_file() {
    let dir = folder("missing");
    let real = dir.join("no-such-folder").join("m.ndjson");
    let Err(Fault::Io(text)) = write_pending(&real, MANIFEST, ID) else {
        panic!("a write into no folder must fail");
    };
    assert!(text.contains("no-such-folder"), "{text}");
    assert!(names(&dir).is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

/// A placing that fails leaves the older file and its own pending file.
#[test]
fn a_rename_that_fails_removes_the_transient_file() {
    let dir = folder("rename");
    let real = dir.join("m.ndjson");
    write_pending(&real, MANIFEST, ID).unwrap();
    fs::create_dir(&real).unwrap();
    fs::write(real.join("inside"), "x").unwrap();
    assert!(matches!(place(&real, MANIFEST, ID), Err(Fault::Io(_))));
    assert_eq!(names(&dir), ["m.ndjson", "m.ndjson.pending"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_manifest_that_is_a_link_is_placed_at_its_target() {
    use std::os::unix::fs::symlink;
    let dir = folder("link");
    fs::create_dir(dir.join("real")).unwrap();
    let base = fs::canonicalize(&dir).unwrap();
    // A target that exists, one that does not yet, and a link to that link.
    fs::write(dir.join("real/a"), "older").unwrap();
    symlink("real/a", dir.join("to-a")).unwrap();
    symlink("real/b", dir.join("to-b")).unwrap();
    symlink("to-b", dir.join("to-to-b")).unwrap();
    assert_eq!(real_place(&dir.join("to-a")).unwrap(), base.join("real/a"));
    assert_eq!(real_place(&dir.join("to-b")).unwrap(), base.join("real/b"));
    assert_eq!(
        real_place(&dir.join("to-to-b")).unwrap(),
        base.join("real/b")
    );
    let real = real_place(&dir.join("to-a")).unwrap();
    write_pending(&real, MANIFEST, ID).unwrap();
    assert_eq!(names(&dir.join("real")), ["a", "a.pending"]);
    place(&real, MANIFEST, ID).unwrap();
    assert!(fs::symlink_metadata(dir.join("to-a"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_to_string(dir.join("to-a")).unwrap(), MANIFEST);
    // A link under the pending name is not the runner's and is not followed.
    symlink("a", dir.join("real/a.pending")).unwrap();
    assert_eq!(pending_state(&real).unwrap(), Pending::Foreign);
    // A dangling loop ends.
    symlink("loop-2", dir.join("loop-1")).unwrap();
    symlink("loop-1", dir.join("loop-2")).unwrap();
    assert!(real_place(&dir.join("loop-1")).is_err());
    fs::remove_dir_all(&dir).unwrap();
}

/// A folder under the name of a leftover is no file of the runner's: it is
/// left, and the run goes on.
#[test]
fn a_folder_under_a_leftovers_name_is_left() {
    let dir = folder("leftover-folder");
    let real = dir.join("m.ndjson");
    let name = format!("m.ndjson.pending.{}", new_run_id());
    fs::create_dir(dir.join(&name)).unwrap();
    write_pending(&real, "{\"run-manifest\":1}\n", &new_run_id()).unwrap();
    assert_eq!(names(&dir), ["m.ndjson.pending".to_string(), name]);
    let _ = fs::remove_dir_all(&dir);
}

/// A chain of links whose end is not there yet is followed to that end, as a
/// chain that ends at a file is. Twenty links, fewer than any system's own
/// bound.
#[cfg(unix)]
#[test]
fn a_long_chain_of_links_is_followed_to_its_end() {
    use std::os::unix::fs::symlink;
    let dir = folder("chain");
    let base = fs::canonicalize(&dir).unwrap();
    symlink("m.ndjson", dir.join("link-1")).unwrap();
    for n in 2..=20 {
        symlink(format!("link-{}", n - 1), dir.join(format!("link-{n}"))).unwrap();
    }
    let first = dir.join("link-20");
    assert_eq!(real_place(&first).unwrap(), base.join("m.ndjson"));
    fs::write(dir.join("m.ndjson"), "older").unwrap();
    assert_eq!(real_place(&first).unwrap(), base.join("m.ndjson"));
    fs::remove_dir_all(&dir).unwrap();
}
