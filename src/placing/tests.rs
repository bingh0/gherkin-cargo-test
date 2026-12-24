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
        while !writers.iter().all(|w| w.is_finished()) {
            assert!(fs::read_to_string(&real).unwrap() == long, "a fragment");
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
