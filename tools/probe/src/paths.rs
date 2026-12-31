//! Paths: links, resolving, relative places, short names, odd names.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::roles::play_as;
use crate::Ask;

/// Copied from `lexical_absolute` in src/lib.rs, to ask what it makes of this
/// system's paths.
fn lexical_absolute(p: &Path) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// Copied from `relative_to` in src/lib.rs.
fn relative_to(base: &Path, target: &Path) -> PathBuf {
    let b: Vec<_> = base.components().collect();
    let t: Vec<_> = target.components().collect();
    if b.first() != t.first() {
        return target.to_path_buf();
    }
    let common = b.iter().zip(t.iter()).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &t[common..] {
        out.push(c);
    }
    out
}

fn relative(base: &Path, target: &Path) -> String {
    relative_to(&lexical_absolute(base), &lexical_absolute(target))
        .display()
        .to_string()
}

fn same(a: &Path, b: &Path) -> &'static str {
    if a == b {
        "the same path"
    } else {
        "ANOTHER path"
    }
}

/// What a child in a role printed, or why there is nothing.
fn child_says(command: &mut std::process::Command) -> String {
    match command.output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Ok(out) => format!(
            "{}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => format!("not started: {}", crate::word(&e)),
    }
}

#[cfg(unix)]
pub fn link_to_file(to: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, link)
}

#[cfg(unix)]
pub fn link_to_folder(to: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, link)
}

#[cfg(windows)]
pub fn link_to_file(to: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(to, link)
}

#[cfg(windows)]
pub fn link_to_folder(to: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(to, link)
}

/// The short 8.3 form of a path, from the command interpreter.
#[cfg(windows)]
fn short_form(path: &Path) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    let line = format!("/d /c for %I in (\"{}\") do @echo %~sI", path.display());
    let out = std::process::Command::new("cmd")
        .raw_arg(line)
        .output()
        .map_err(|e| crate::word(&e))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(PathBuf::from(text))
}

#[cfg(not(windows))]
fn short_form(_: &Path) -> Result<PathBuf, String> {
    Err("this system has no short names".to_string())
}

#[cfg(unix)]
fn not_unicode() -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(b"na\xffme".to_vec())
}

#[cfg(windows)]
fn not_unicode() -> std::ffi::OsString {
    use std::os::windows::ffi::OsStringExt;
    // A high surrogate with no low one after it.
    std::ffi::OsString::from_wide(&[0x6e, 0x61, 0xd800, 0x6d, 0x65])
}

pub fn paths(ask: &Ask) {
    let temp = std::env::temp_dir();
    let real_temp = fs::canonicalize(&temp);
    ask.say(
        "temp-given",
        "the temporary folder as given",
        temp.display().to_string(),
    );
    ask.told_as(
        "temp-resolved",
        "the temporary folder resolved (fs::canonicalize)",
        &real_temp,
        |p| format!("{} ({})", p.display(), same(p, &temp)),
    );
    let links: Vec<String> = temp
        .ancestors()
        .filter_map(|p| {
            Some(format!(
                "{} -> {}",
                p.display(),
                fs::read_link(p).ok()?.display()
            ))
        })
        .collect();
    ask.say(
        "temp-link",
        "the links on the way to the temporary folder",
        if links.is_empty() {
            "none".to_string()
        } else {
            links.join(", ")
        },
    );
    let cwd = std::env::current_dir();
    ask.told_as("cwd-given", "the working folder", &cwd, |p| {
        p.display().to_string()
    });
    ask.told_as(
        "cwd-resolved",
        "the working folder resolved",
        &cwd.and_then(|p| Ok((fs::canonicalize(&p)?, p))),
        |(r, p)| format!("{} ({})", r.display(), same(r, p)),
    );

    // A project in the temporary folder, as the proofs make one.
    let project = ask.folder("a project of some length");
    let real_project = fs::canonicalize(&project).unwrap_or_else(|_| project.clone());
    let feature = project.join("counter one.feature");
    fs::write(&feature, "Feature: C\n").expect("write a file");
    let child_cwd = child_says(play_as("cwd").current_dir(&project));
    ask.say(
        "cwd-in-child",
        "started in a folder of the temporary folder: the working folder the child sees",
        format!(
            "{child_cwd} (as given: {}; as resolved: {})",
            child_cwd == project.display().to_string(),
            child_cwd == real_project.display().to_string()
        ),
    );
    let child_cwd = PathBuf::from(child_cwd);
    let real_feature = fs::canonicalize(&feature).unwrap_or_else(|_| feature.clone());
    ask.say(
        "relative-given",
        "the place of a file given unresolved, from that child's working folder, as src/lib.rs computes it",
        relative(&child_cwd, &feature),
    );
    ask.say(
        "relative-resolved",
        "the same for the file resolved",
        relative(&child_cwd, &real_feature),
    );
    ask.say(
        "relative-both-resolved",
        "the same with both resolved",
        relative(&real_project, &real_feature),
    );
    ask.say(
        "resolved-form",
        "a file resolved: the path, and its first component",
        format!(
            "{} ({:?})",
            real_feature.display(),
            real_feature.components().next()
        ),
    );
    ask.say(
        "strip-given",
        "strip_prefix of the folder as given from the file resolved",
        format!("{:?}", real_feature.strip_prefix(&project)),
    );
    ask.say(
        "strip-resolved",
        "strip_prefix of the folder resolved from the file resolved",
        format!("{:?}", real_feature.strip_prefix(&real_project)),
    );
    let slash = PathBuf::from(format!("{}/counter one.feature", real_project.display()));
    ask.told(
        "resolved-slash",
        "open a file by the resolved folder, a / and its name",
        &fs::File::open(slash),
    );
    let up = PathBuf::from(format!(
        "{}{sep}..{sep}{}{sep}counter one.feature",
        real_project.display(),
        "a project of some length",
        sep = std::path::MAIN_SEPARATOR
    ));
    ask.told(
        "resolved-dots",
        "open a file by the resolved folder and a .. in the path",
        &fs::File::open(up),
    );

    ask.part(|ask| short_names(ask, &feature, &real_feature, &child_cwd));
    ask.part(executables);
    ask.part(names);
}

fn short_names(ask: &Ask, feature: &Path, real_feature: &Path, child_cwd: &Path) {
    match short_form(feature) {
        Err(why) => ask.not_asked("short-name", "the short 8.3 form of a file's path", &why),
        Ok(short) => {
            ask.say(
                "short-name",
                "the short 8.3 form of a file's path",
                format!("{} ({})", short.display(), same(&short, feature)),
            );
            ask.told_as(
                "short-resolved",
                "does resolving the short form give the long one",
                &fs::canonicalize(&short),
                |p| format!("{} ({})", p.display(), same(p, real_feature)),
            );
            ask.say(
                "short-relative",
                "the place of the file given by its short form, from the child's working folder",
                relative(child_cwd, &short),
            );
        }
    }
}

/// Names of files, and forms of paths.
fn names(ask: &Ask) {
    let odd = ask.folder("odd").join(not_unicode());
    ask.told_as(
        "not-unicode",
        "make a file whose name is not valid UTF-8 (Windows: UTF-16), and read it back",
        &fs::write(&odd, "x").and_then(|()| {
            let name = fs::read_dir(odd.parent().expect("a folder"))?
                .next()
                .expect("one file")?
                .file_name();
            Ok(name)
        }),
        |name| {
            format!(
                "made; listed as {name:?}, the same name: {}",
                *name == not_unicode()
            )
        },
    );
    let folder = ask.folder("backslash");
    let made = fs::write(folder.join("a\\b"), "x");
    let listed: Vec<_> = fs::read_dir(&folder)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    ask.told_as(
        "backslash-name",
        "make a file whose name holds a backslash",
        &made,
        |()| format!("made; listed as {listed:?}"),
    );
    let folder = ask.folder("case");
    let _ = fs::write(folder.join("Case.txt"), "x");
    ask.say(
        "letter-case",
        "is Case.txt found as cASE.TXT; and are the two equal as Path",
        format!(
            "found: {}; equal: {}",
            folder.join("cASE.TXT").exists(),
            Path::new("Case.txt") == Path::new("cASE.TXT")
        ),
    );
    let forms: Vec<String> = ["/a", "\\a", "C:a", "C:/a", "\\\\?\\C:\\a"]
        .iter()
        .map(|p| format!("{p} {}", Path::new(p).is_absolute()))
        .collect();
    ask.say(
        "absolute",
        "which forms are absolute (Path::is_absolute)",
        forms.join(", "),
    );
    ask.say(
        "location",
        "the file the compiler gives a panic's place",
        std::panic::Location::caller().file(),
    );
    // Longer than the 260 characters old Windows calls take.
    let mut long = ask.folder("long");
    while long.as_os_str().len() < 300 {
        long.push("a-folder-with-a-name-of-forty-characters");
    }
    let made = fs::create_dir_all(&long).and_then(|()| fs::write(long.join("m.ndjson"), "x"));
    ask.told(
        "long",
        "make a file whose path is longer than 300 characters",
        &made,
    );
}

/// `current_exe`, which the run's file is addressed with: the supervisor's
/// must be the copy's.
fn executables(ask: &Ask) {
    let exe = std::env::current_exe();
    ask.told_as("exe-given", "current_exe as given", &exe, |p| {
        p.display().to_string()
    });
    let Ok(exe) = exe else { return };
    ask.told_as(
        "exe-resolved",
        "current_exe resolved",
        &fs::canonicalize(&exe),
        |p| format!("{} ({})", p.display(), same(p, &exe)),
    );
    let folder = ask.folder("exe");
    let link = folder.join(if cfg!(windows) { "link.exe" } else { "link" });
    let mut ways = vec![("exe-in-child", "started by current_exe", exe.clone())];
    match link_to_file(&exe, &link) {
        Ok(()) => ways.push(("exe-by-link", "started through a link", link)),
        Err(e) => ask.told("exe-by-link", "make a link to the binary", &Err::<(), _>(e)),
    }
    if cfg!(windows) || cfg!(target_os = "macos") {
        let upper = exe.with_file_name(
            exe.file_name()
                .map(|n| n.to_string_lossy().to_uppercase())
                .unwrap_or_default(),
        );
        ways.push(("exe-other-case", "started by its name in capitals", upper));
    }
    if let Ok(short) = short_form(&exe) {
        ways.push(("exe-by-short", "started by its short 8.3 path", short));
    }
    for (id, how, path) in ways {
        // The role prints its own current_exe and that of a child it starts
        // by it, as a supervisor starts its copy.
        let says = child_says(&mut crate::roles::play_by(&path, "exe-twice"));
        let answer = match says.split_once('\n') {
            Some((own, copy)) if own.trim() == copy.trim() => format!(
                "{} ({}); its copy says the same",
                own.trim(),
                same(Path::new(own.trim()), &path)
            ),
            Some((own, copy)) => {
                format!("{}; ITS COPY SAYS ANOTHER: {}", own.trim(), copy.trim())
            }
            None => says,
        };
        ask.say(
            id,
            &format!("{how}: what current_exe gives there, and in the copy it starts"),
            answer,
        );
    }
}
