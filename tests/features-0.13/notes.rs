// The release-notes step of the `@D71` outline of
// how-a-refusal-arrives.feature: "a reader of the upgrade section of the
// release notes finds that same name beside that refusal". The step reads
// docs/release-notes-0.13.0.md as it is in the repository. It holds when the
// upgrade section has a table row for the name, and the message of that row
// fits the message the runner printed: a name that is missing, and a message
// that the runner does not print, are both red.

use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;

pub const STEP: &str =
    "a reader of the upgrade section of the release notes finds that same name beside that refusal";

/// The release notes, as committed.
pub fn release_notes() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/release-notes-0.13.0.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The lines after the one that is `heading`, up to the next that begins with
/// `end`. By lines, so that either line end of a checkout will do.
fn lines_under<'a>(lines: &[&'a str], heading: &str, end: &str) -> Vec<&'a str> {
    let at = lines
        .iter()
        .position(|l| *l == heading)
        .unwrap_or_else(|| panic!("the release notes have the heading {heading:?}"));
    lines[at + 1..]
        .iter()
        .take_while(|l| !l.starts_with(end))
        .copied()
        .collect()
}

/// The lines of the upgrade section: to the next heading of its level.
fn upgrade_section(notes: &str) -> Vec<&str> {
    let lines: Vec<&str> = notes.lines().collect();
    lines_under(&lines, "## The upgrade section", "## ")
}

/// The message cell of the row of `name` in the section's table of refusals.
fn message_cell<'a>(section: &[&'a str], name: &str) -> Option<&'a str> {
    let head = format!("| `{name}` | ");
    section
        .iter()
        .find_map(|l| l.strip_prefix(head.as_str()))
        .map(|rest| rest.trim_end().trim_end_matches('|').trim_end())
}

/// The cell as a pattern: its words as written, and anything where it has
/// `<...>` in code marks, which is what the runner fills in.
fn cell_pattern(cell: &str) -> Regex {
    let mut pattern = String::from("^");
    let mut rest = cell;
    while let Some(open) = rest.find("`<") {
        pattern.push_str(&regex::escape(&rest[..open]));
        let close = rest[open..]
            .find(">`")
            .unwrap_or_else(|| panic!("a `<` with no `>` in {cell:?}"));
        pattern.push_str(".*");
        rest = &rest[open + close + 2..];
    }
    pattern.push_str(&regex::escape(rest));
    pattern.push('$');
    Regex::new(&pattern).expect("the cell makes a pattern")
}

/// Whether the upgrade section of `notes` names the refusal of `line` beside
/// its message. `line` is a line the runner printed, `...error[<name>]: ...`.
pub fn names_the_refusal(notes: &str, line: &str) -> Result<(), String> {
    let at = line
        .find("error[")
        .ok_or_else(|| format!("no refusal in {line:?}"))?;
    let (name, message) = line[at + "error[".len()..]
        .split_once("]: ")
        .ok_or_else(|| format!("no name in {line:?}"))?;
    let cell = message_cell(&upgrade_section(notes), name).ok_or_else(|| {
        format!("the upgrade section of the release notes has no row for `{name}`")
    })?;
    if cell_pattern(cell).is_match(message) {
        Ok(())
    } else {
        Err(format!(
            "the upgrade section names `{name}` beside another message.\n  the notes: {cell}\n  the runner: {message}"
        ))
    }
}

/// The names whose row this process has fitted to a line a run printed.
static FITTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The step: the notes of the repository name the refusal of `line`.
pub fn upgrade_section_names(line: &str) {
    // As a checkout has the file, with either line end (Windows: CRLF).
    let notes = release_notes().replace("\r\n", "\n");
    for notes in [notes.replace('\n', "\r\n"), notes] {
        if let Err(why) = names_the_refusal(&notes, line) {
            panic!("{why}");
        }
    }
    let (_, rest) = line.split_once("error[").expect("a refusal");
    let (name, _) = rest.split_once(']').expect("a name");
    FITTED.lock().expect("the names").insert(name.to_string());
}

/// The names of the section's table that no line has been fitted to.
pub fn rows_not_fitted() -> Vec<String> {
    let notes = release_notes();
    let fitted = FITTED.lock().expect("the names");
    let table = lines_under(
        &upgrade_section(&notes),
        "### Every new refusal, its message and its fix",
        "#",
    );
    table
        .iter()
        .filter_map(|l| l.strip_prefix("| `")?.split_once("` | "))
        .map(|(name, _)| name.to_string())
        .filter(|name| !fitted.contains(name))
        .collect()
}
