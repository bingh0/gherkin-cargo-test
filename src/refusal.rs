//! The refusal frame of 0.13.0 (D71, D119, D143; the names proposal, part A1).
//!
//! Every refusal and red that 0.13.0 adds prints as
//!
//! ```text
//! <place>: error[<name>]: <message>
//! ```
//!
//! The place is `file:line`, the path relative to the package folder with `/`
//! on every operating system; `file:` with no line for a fault in a whole file;
//! with no findable place the line starts at `error[<name>]:` and the message
//! says the place could not be found. The runner never guesses a place. A line
//! the runner prints on its own starts `gherkin-cargo-test: `; a raised
//! refusal (a panic's message, a failing trial's message) is the same text
//! without that prefix. Refusals of earlier releases keep their wording and get
//! no name (D79): nothing here touches them.
//!
//! A raised refusal is on record in this process (`RECORD`), whatever the code
//! around it does with the panic. A run that holds one is red and places no
//! manifest (D21, D152): see `Features::feature`, `Features::run` and
//! `ManifestRecorder::account` in `lib.rs`. The supervisor of the run is told
//! too, for a copy that something ends before its own end.

use std::collections::HashSet;
use std::io::Write as _;
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Every short fixed name the Rust runner takes from part A2 of the names
/// proposal (the rows whose runner is "both" or "gct"), plus `not-utf8`.
/// Each name is defined here and nowhere else (A1: "an enum in gct").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusalName {
    // What an author wrote (A2 rows 1, 5-10, 12, 13).
    WholeSentence,
    InvisibleCharacter,
    UndeclaredNeed,
    UnusedNeed,
    UnexplainedNeed,
    UndecidedNeed,
    DuplicateNeed,
    DuplicateFeatureName,
    NearMissNeedTag,
    // Reds about the run (A2 rows 17-20, 22-24).
    EarlyExit,
    UnplacedManifest,
    AllUnmet,
    HostLacksNeed,
    ForeignPendingFile,
    CopyStartFailed,
    CopyStopped,
    // The two lines of the supervisor that had no name (the owner's accepted
    // drafts of 2026-12-29).
    CopyEndUnknown,
    CopyReportFailed,
    // The failing test of a scenario this host cannot run that a flag started
    // (the same ruling); this runner's own.
    UnmetScenario,
    // Faults the docket implies (A2 rows 32, 34).
    InvalidNeedName,
    DuplicateTestName,
    // PROPOSED NAME, NOT YET APPROVED BY THE OWNER (map question 7): gnt's
    // build added it and marks it so; it is not a row of part A2.
    NotUtf8,
    // PROPOSED FOR THIS RUNNER, NOT YET APPROVED BY THE OWNER (map question
    // 11): the sibling's name and words (its D166), which the proposal gives
    // to the sibling only. A placing that fails has no trial left to fail in.
    ManifestPlacingFailed,
    // Admitted by the owner on 2026-12-29 (unit O): a second call of `run()`
    // in one process. No row of part A2; this runner's own.
    SecondRun,
}

impl RefusalName {
    /// Every name, in the order of part A2, then those that are no row of it
    /// for this runner.
    #[cfg(test)]
    pub(crate) const ALL: [RefusalName; 24] = [
        RefusalName::WholeSentence,
        RefusalName::InvisibleCharacter,
        RefusalName::UndeclaredNeed,
        RefusalName::UnusedNeed,
        RefusalName::UnexplainedNeed,
        RefusalName::UndecidedNeed,
        RefusalName::DuplicateNeed,
        RefusalName::DuplicateFeatureName,
        RefusalName::NearMissNeedTag,
        RefusalName::EarlyExit,
        RefusalName::UnplacedManifest,
        RefusalName::AllUnmet,
        RefusalName::HostLacksNeed,
        RefusalName::ForeignPendingFile,
        RefusalName::CopyStartFailed,
        RefusalName::CopyStopped,
        RefusalName::CopyEndUnknown,
        RefusalName::CopyReportFailed,
        RefusalName::UnmetScenario,
        RefusalName::InvalidNeedName,
        RefusalName::DuplicateTestName,
        RefusalName::NotUtf8,
        RefusalName::ManifestPlacingFailed,
        RefusalName::SecondRun,
    ];

    /// The name as users read it, between the brackets of `error[...]`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            RefusalName::WholeSentence => "whole-sentence",
            RefusalName::InvisibleCharacter => "invisible-character",
            RefusalName::UndeclaredNeed => "undeclared-need",
            RefusalName::UnusedNeed => "unused-need",
            RefusalName::UnexplainedNeed => "unexplained-need",
            RefusalName::UndecidedNeed => "undecided-need",
            RefusalName::DuplicateNeed => "duplicate-need",
            RefusalName::DuplicateFeatureName => "duplicate-feature-name",
            RefusalName::NearMissNeedTag => "near-miss-need-tag",
            RefusalName::EarlyExit => "early-exit",
            RefusalName::UnplacedManifest => "unplaced-manifest",
            RefusalName::AllUnmet => "all-unmet",
            RefusalName::HostLacksNeed => "host-lacks-need",
            RefusalName::ForeignPendingFile => "foreign-pending-file",
            RefusalName::CopyStartFailed => "copy-start-failed",
            RefusalName::CopyStopped => "copy-stopped",
            RefusalName::CopyEndUnknown => "copy-end-unknown",
            RefusalName::CopyReportFailed => "copy-report-failed",
            RefusalName::UnmetScenario => "unmet-scenario",
            RefusalName::InvalidNeedName => "invalid-need-name",
            RefusalName::DuplicateTestName => "duplicate-test-name",
            RefusalName::NotUtf8 => "not-utf8",
            RefusalName::ManifestPlacingFailed => "manifest-placing-failed",
            RefusalName::SecondRun => "second-run",
        }
    }
}

/// Where a refusal's fault is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// `file:line`; `file` already relative to the package folder, with `/`.
    Line { file: String, line: u32 },
    /// `file:` with no line: a fault in a whole file.
    File(String),
    /// The place could not be found. `subject` names what has no place, for
    /// the sentence "The place of this <subject> could not be found."
    NotFound { subject: &'static str },
    /// There is no single place (A1): the line starts at `error[<name>]:` and
    /// says nothing about a place.
    Unplaced,
}

/// The text of a refusal, without the `gherkin-cargo-test: ` prefix.
pub(crate) fn frame_text(name: RefusalName, place: &Place, message: &str) -> String {
    let n = name.as_str();
    match place {
        Place::Line { file, line } => format!("{file}:{line}: error[{n}]: {message}"),
        Place::File(file) => format!("{file}: error[{n}]: {message}"),
        Place::NotFound { subject } => {
            format!("error[{n}]: {message} The place of this {subject} could not be found.")
        }
        Place::Unplaced => format!("error[{n}]: {message}"),
    }
}

/// The prefix of a line the runner prints on its own (A1).
pub(crate) const PREFIX: &str = "gherkin-cargo-test: ";

// --- On record --------------------------------------------------------------

/// Every refusal raised in this process, in order. Process-wide on purpose:
/// a refusal must reach the end of the run whatever the code around it does
/// with the panic (`catch_unwind`, a thread nobody joins). It is never
/// cleared.
static RECORD: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record() -> std::sync::MutexGuard<'static, Vec<String>> {
    // A panic while the lock is held cannot leave the list half-written (a
    // push is the only write), so a poisoned lock is still a true record.
    RECORD.lock().unwrap_or_else(|e| e.into_inner())
}

/// How many refusals this process has on record.
pub(crate) fn recorded() -> usize {
    record().len()
}

/// Stop with the first refusal recorded at or after `since`, if there is one.
/// The stop is `resume_unwind`, which does not call the panic hook: a refusal
/// that was raised was printed then, by the hook, and one put on record without
/// a panic (`put_on_record`) is said by its check trial; `run` says either at
/// its end (`say_at_the_end`).
/// The payload is the refusal's text, for a caller of a lower-level entry point
/// that catches the stop.
pub(crate) fn stop_if_recorded_since(since: usize) {
    let first = record().get(since).cloned();
    if let Some(text) = first {
        std::panic::resume_unwind(Box::new(text));
    }
}

/// Put a refusal on record and raise it at the point of the fault: a panic
/// whose message is the framed text. `#[track_caller]` through every caller
/// up to the public entry point, so the panic names the author's line.
#[track_caller]
pub(crate) fn raise(name: RefusalName, place: Place, message: &str) -> ! {
    let text = frame_text(name, &place, message);
    record().push(text.clone());
    crate::supervise::note_refusal();
    panic!("{text}");
}

/// Put a refusal on record WITHOUT raising it, and give its text: for a fault
/// of a folder or of a feature file, known before any scenario runs, that
/// arrives as a failing check trial carrying the text. The record keeps the
/// run red and without a manifest whatever a selection hides (D21, D152).
///
/// The text is also kept as not yet shown. A caller whose failing trial
/// carries the text MUST call `mark_shown` with it as the trial fails, or the
/// end of the run prints it a second time. The record cannot be taken back,
/// so only a refusal the whole run is to report may come through here (not
/// one found while merely reading names: the name pass reads a file as the
/// runner does and leaves out one that holds a refusal of its own, so
/// `parse_feature` stays free of the record).
pub(crate) fn put_on_record(name: RefusalName, place: &Place, message: &str) -> String {
    let text = frame_text(name, place, message);
    put_text_on_record(&text);
    text
}

/// `put_on_record` for a text that is already framed (a refusal of a feature
/// file, framed where its characters are read; the narrowest reading for Rust
/// of D61, one refusal per run, read as the JavaScript runner's: map
/// question 10).
pub(crate) fn put_text_on_record(text: &str) {
    record().push(text.to_string());
    crate::supervise::note_refusal();
    unshown().push(text.to_string());
}

/// The texts put on record by `put_on_record` and `put_text_on_record` that no trial has shown yet.
static UNSHOWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn unshown() -> std::sync::MutexGuard<'static, Vec<String>> {
    UNSHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every text that a check trial of any run of this process has shown.
static SHOWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn shown() -> std::sync::MutexGuard<'static, Vec<String>> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The check trial that carries `text` is about to fail with it: libtest
/// prints it, so the end of the run need not.
pub(crate) fn mark_shown(text: &str) {
    shown().push(text.to_string());
    unshown().retain(|t| t != text);
}

/// The texts no trial has shown yet, each with the runner's prefix, one per
/// line, in the order they were put on record; None when there are none. The
/// texts stay unshown: `run` prints them once at its end (`print_unshown`).
// For the unsupervised run alone, and for the unit tests of the crate, which
// the packaged crate runs without the feature too.
#[cfg(any(test, feature = "unsupervised-test-seam"))]
pub(crate) fn unshown_lines() -> Option<String> {
    let texts = unshown();
    if texts.is_empty() {
        return None;
    }
    Some(
        texts
            .iter()
            .map(|t| format!("{PREFIX}{t}"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Print, once, every text put on record that no trial showed: a selection
/// (a name filter, `--skip`, `--exact`, `--list`, `--ignored`) hid the check
/// trial, and the run is red all the same, so it says why (D96 names both
/// files, D119 names a place). Called before the run exits red.
pub(crate) fn print_unshown() {
    for text in unshown().drain(..) {
        say_own(&text);
    }
}

/// THE write of a line of the runner to the standard error, whole, as given.
/// Every line said on a road of `run()` comes through here, in the first
/// process, in the supervising part and in the copy outside the trials. It
/// never unwinds: a line that cannot be written is lost, and the run ends with
/// the code it had. `eprintln!` would panic out of `run()`, and a `main` that
/// catches that could end green. `no_line_of_the_runner_unwinds` holds the few
/// places that may use the macro.
pub(crate) fn say_line(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// `say_line` of a line of the runner's own, which gets the runner's prefix.
pub(crate) fn say_own(text: &str) {
    say_line(&format!("{PREFIX}{text}"));
}

/// What `run()` says before it ends red for the record. With no failed trial of
/// its own, nothing else at the end says why, so every refusal on record is
/// printed, once each text, in the order they were put on record (once each
/// text is the builder's choice, for review); a raised refusal that the code
/// caught is among them. A text that a check trial showed, one of an earlier
/// unsupervised run too, is left out. Where a trial of this run failed, the run ends
/// with a reason already, and only the texts that no trial showed are printed
/// (`print_unshown`): a refusal that step code caught then stands only where
/// the panic hook printed it.
pub(crate) fn say_at_the_end(trial_failed: bool) {
    if trial_failed {
        return print_unshown();
    }
    let texts = record().clone();
    let shown = shown().clone();
    let mut said: HashSet<&str> = shown.iter().map(String::as_str).collect();
    for text in texts.iter().filter(|t| said.insert(t.as_str())) {
        say_own(text);
    }
}

// --- The place of a caller --------------------------------------------------

/// The place of the user's line that called a `#[track_caller]` entry point.
///
/// `Location::file()` is the path as rustc was given it: relative to the
/// package folder for a lone package (`tests/steps.rs`), relative to the
/// WORKSPACE root for a workspace member (`member/tests/steps.rs`), absolute
/// for a crate outside the workspace (a registry or git dependency), with the
/// operating system's separator. The run's working directory is the package
/// folder (cargo runs a test target there). So: an absolute path is made
/// relative to the working directory; a relative one is looked for under the
/// working directory and then under each folder above it, and the first that
/// names an existing file is the place, made relative to the working
/// directory. Found nowhere (the binary run from another folder, or a path
/// remapped at build time): the place could not be found, and the refusal
/// says so. Decided in unit A (the contract does not say how gct finds the
/// package folder; A1 says only that the path is relative to it).
pub(crate) fn caller_place(loc: &Location<'_>, subject: &'static str) -> Place {
    let cwd = std::env::current_dir().ok();
    match cwd.and_then(|cwd| place_file(loc.file(), &cwd, &|p: &Path| p.is_file())) {
        Some(file) => Place::Line {
            file,
            line: loc.line(),
        },
        None => Place::NotFound { subject },
    }
}

/// `file` (as `Location::file()` gives it) relative to `cwd`, with `/`, or
/// None when it names no existing file. Looks for the file only through
/// `exists`; `absolute_beside` reads where the links on the way to an absolute
/// `file` lead.
pub(crate) fn place_file(file: &str, cwd: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<String> {
    let given = Path::new(file);
    let found: PathBuf = if given.is_absolute() {
        if !exists(given) {
            return None;
        }
        // A dependency's file, given by whatever name cargo knows its folder.
        crate::absolute_beside(cwd, given)
    } else {
        cwd.ancestors()
            .map(|dir| dir.join(given))
            .find(|p| exists(p))
            .map(|p| crate::lexical_absolute(&p))?
    };
    let rel = crate::relative_to(&crate::lexical_absolute(cwd), &found);
    if rel.is_absolute() {
        // Roots that cannot reach each other (two Windows drives): the path
        // as found, with `/`.
        return Some(rel.to_string_lossy().replace('\\', "/"));
    }
    Some(
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

// --- Whole-sentence patterns (D4, D5, D6, D119) -----------------------------
//
// A regex pattern is accepted only if it is WRITTEN in the whole-sentence form:
// it starts with ^, ends with $, keeps every alternation bar inside a group, and
// has no multi-line flag. One pass over the pattern's text that knows the
// regex crate's escapes, classes (nested, with a leading `]` or `-` literal,
// `[:alpha:]`), groups, flag groups and free-spacing mode. It never decides
// what a pattern means: a correct pattern written another way is refused all
// the same, with a message that says so (D5).
//
// Read as gnt reads it (index.js, `wholeSentenceReading`): an anchor counts
// only as the very first (^) or very last ($) character of the text, never
// one inside a group, escaped or in a class; a bar counts at a group depth of
// zero. Rust has no flags outside the pattern, so the multi-line flag is a flag
// group that turns `m` on, anywhere outside a class: `(?m)`, `(?im)`, `(?m:...)`,
// `(?m-i)`. `(?-m)` turns it off and is not the fault.
//
// Decided in unit A, where DESIGN.md leaves the Rust grammar to the build:
// - free-spacing mode (`x`): whitespace and `#` comments are skipped as the
//   regex crate skips them, so a bar or parenthesis inside a comment counts
//   for nothing; the anchors are still the very first and very last
//   characters of the text, so a pattern that ends in whitespace or a comment
//   has "no $ at the end";
// - a standalone multi-line marker with no colon, `(?m)`, is the same fault
//   in the same words as `(?m:...)`: "it has the multi-line flag" (A2 row 1's
//   words; gnt's longer text tells an inline group from a flag outside the
//   pattern, which Rust does not have);
// - the check runs after the pattern compiles: an invalid pattern keeps its
//   0.12.0 message (D79), and the scan only ever reads valid syntax.

/// What the whole-sentence form lacks, read from how a pattern is written.
struct Reading {
    no_caret: bool,
    no_dollar: bool,
    bar: bool,
    /// Every flag group that turns the multi-line flag on, in order.
    multiline: Vec<FlagGroup>,
    /// Where the run of standalone flag groups at the very start ends (0 when
    /// the text does not start with one): the D6 marker before the `^`.
    leading_flags_end: usize,
    /// The text ends inside a free-spacing comment.
    ends_in_comment: bool,
}

/// A flag group: `(?flags)` or `(?flags:`.
struct FlagGroup {
    /// Byte index of its `(`.
    start: usize,
    /// Byte index just past its `)` or `:`.
    end: usize,
    on: String,
    off: Option<String>,
    standalone: bool,
}

/// Skip free-spacing whitespace and comments from `k`. Returns the new index
/// and whether the text ended inside a comment.
fn skip_space(cs: &[(usize, char)], mut k: usize) -> (usize, bool) {
    while k < cs.len() {
        let c = cs[k].1;
        if c.is_whitespace() {
            k += 1;
        } else if c == '#' {
            while k < cs.len() && cs[k].1 != '\n' {
                k += 1;
            }
            if k == cs.len() {
                return (k, true);
            }
            k += 1;
        } else {
            break;
        }
    }
    (k, false)
}

/// The flag group starting at `cs[k] == '('`, if it is one: the index just
/// past it and the group. `j` is the index of the `?` (after any
/// free-spacing skip).
fn flag_group(cs: &[(usize, char)], k: usize, j: usize) -> Option<(usize, FlagGroup)> {
    if j >= cs.len() || cs[j].1 != '?' {
        return None;
    }
    let mut m = j + 1;
    let (mut on, mut off, mut neg) = (String::new(), String::new(), false);
    while m < cs.len() {
        match cs[m].1 {
            '-' if !neg => neg = true,
            c @ ('i' | 'm' | 's' | 'U' | 'u' | 'x' | 'R') => {
                if neg {
                    off.push(c)
                } else {
                    on.push(c)
                }
            }
            ')' | ':' => break,
            _ => return None,
        }
        m += 1;
    }
    if m >= cs.len() {
        return None;
    }
    let standalone = cs[m].1 == ')';
    let end = cs[m].0 + 1;
    Some((
        m + 1,
        FlagGroup {
            start: cs[k].0,
            end,
            on,
            off: neg.then_some(off),
            standalone,
        },
    ))
}

/// Apply a flag group's `x` to the free-spacing state.
fn with_x(x: bool, g: &FlagGroup) -> bool {
    if g.off.as_deref().is_some_and(|o| o.contains('x')) {
        false
    } else if g.on.contains('x') {
        true
    } else {
        x
    }
}

fn read(src: &str) -> Reading {
    let cs: Vec<(usize, char)> = src.char_indices().collect();
    let n = cs.len();
    // Free-spacing state for each open group; the base level is index 0.
    let mut x: Vec<bool> = vec![false];
    // Class nesting, and where a class has just opened: 0 not opening, 1 just
    // after `[` (may take `^`), 2 after `^` (may take `-` or a literal `]`),
    // 3 after a leading `-` (may take more `-`).
    let mut cls = 0usize;
    let mut open = 0u8;
    let mut r = Reading {
        no_caret: !src.starts_with('^'),
        no_dollar: true,
        bar: false,
        multiline: Vec::new(),
        leading_flags_end: 0,
        ends_in_comment: false,
    };
    let mut leading = true;
    let mut k = 0usize;
    while k < n {
        let xon = *x.last().unwrap_or(&false);
        if xon {
            let (next, in_comment) = skip_space(&cs, k);
            if in_comment {
                r.ends_in_comment = true;
            }
            if next != k {
                k = next;
                leading = false;
                continue;
            }
        }
        let (i, c) = cs[k];
        if c == '\\' {
            // An escape: one character, or a braced argument for
            // \x{..} \u{..} \U{..} \p{..} \P{..} \b{..}.
            k += 1;
            if k < n
                && matches!(cs[k].1, 'x' | 'u' | 'U' | 'p' | 'P' | 'b')
                && k + 1 < n
                && cs[k + 1].1 == '{'
            {
                while k < n && cs[k].1 != '}' {
                    k += 1;
                }
            }
            k += 1;
            open = 0;
            leading = false;
            continue;
        }
        if cls > 0 {
            match (open, c) {
                (1, '^') => open = 2,
                (1..=3, '-') => open = 3,
                (1 | 2, ']') => open = 0, // a literal `]` at the start of a class
                (_, '[') => {
                    // A nested class, or `[:name:]`: both open and close once.
                    cls += 1;
                    open = 1;
                }
                (_, ']') => {
                    cls -= 1;
                    open = 0;
                }
                _ => open = 0,
            }
            k += 1;
            continue;
        }
        match c {
            '[' => {
                cls = 1;
                open = 1;
                leading = false;
                k += 1;
            }
            '(' => {
                let j = if xon { skip_space(&cs, k + 1).0 } else { k + 1 };
                match flag_group(&cs, k, j) {
                    Some((next, g)) if g.standalone => {
                        let level = x.len() - 1;
                        x[level] = with_x(x[level], &g);
                        if leading && g.start == r.leading_flags_end {
                            r.leading_flags_end = g.end;
                        }
                        if g.on.contains('m') {
                            r.multiline.push(g);
                        }
                        k = next;
                        continue;
                    }
                    Some((next, g)) => {
                        let inner = with_x(*x.last().unwrap_or(&false), &g);
                        x.push(inner);
                        if g.on.contains('m') {
                            r.multiline.push(g);
                        }
                        k = next;
                    }
                    None => {
                        let cur = *x.last().unwrap_or(&false);
                        x.push(cur);
                        k += 1;
                        // A capture name is no pattern text: regex-syntax lets
                        // `[` and `]` stand in it (first review, F2).
                        if j < n && cs[j].1 == '?' {
                            let mut m = j + 1;
                            if m < n && cs[m].1 == 'P' {
                                m += 1;
                            }
                            if m < n && cs[m].1 == '<' {
                                while m < n && cs[m].1 != '>' {
                                    m += 1;
                                }
                                k = (m + 1).min(n);
                            }
                        }
                    }
                }
                leading = false;
            }
            ')' => {
                if x.len() > 1 {
                    x.pop();
                }
                leading = false;
                k += 1;
            }
            '|' => {
                if x.len() == 1 {
                    r.bar = true;
                }
                leading = false;
                k += 1;
            }
            '$' => {
                if i + 1 == src.len() {
                    r.no_dollar = false;
                }
                leading = false;
                k += 1;
            }
            _ => {
                leading = false;
                k += 1;
            }
        }
    }
    r
}

/// The faults of a pattern, in the order of the template.
fn faults(r: &Reading) -> Vec<&'static str> {
    let mut f = Vec::new();
    if r.no_caret {
        f.push("it does not start with ^");
    }
    if r.no_dollar {
        f.push("it does not end with $");
    }
    if r.bar {
        f.push("it has a bar outside every group");
    }
    if !r.multiline.is_empty() {
        f.push("it has the multi-line flag");
    }
    f
}

/// "a", "a and b", "a, b and c" (gnt's `listOf`).
fn list_of(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The pattern written in the whole-sentence form, and the sentence that
/// warns when its body begins with `\B` (gnt's blocker; the regex crate has
/// no lookbehind, so `\B` is the one case in Rust).
fn whole_sentence_form(src: &str) -> (String, bool) {
    let r = read(src);
    // Every multi-line flag group without its `m`, in one pass.
    let mut s = String::with_capacity(src.len());
    let mut last = 0;
    for g in &r.multiline {
        s.push_str(&src[last..g.start]);
        let on: String = g.on.chars().filter(|&c| c != 'm').collect();
        if !(g.standalone && on.is_empty() && g.off.is_none()) {
            s.push_str("(?");
            s.push_str(&on);
            if let Some(off) = &g.off {
                s.push('-');
                s.push_str(off);
            }
            s.push(if g.standalone { ')' } else { ':' });
        }
        last = g.end;
    }
    s.push_str(&src[last..]);
    let after = read(&s);
    // D6: a flag marker written before the `^` moves after it.
    let mut body = if !after.no_caret {
        s[1..].to_string()
    } else if after.leading_flags_end > 0 && s[after.leading_flags_end..].starts_with('^') {
        format!(
            "{}{}",
            &s[..after.leading_flags_end],
            &s[after.leading_flags_end + 1..]
        )
    } else {
        s.clone()
    };
    if !after.no_dollar {
        body.pop();
    }
    if after.ends_in_comment {
        // A body ending in a free-spacing comment would swallow the `)` and
        // `$` added after it (decided in unit A).
        body.push('\n');
    }
    // Read before the wrap for a bar, as gnt does (first review, F1). A flag
    // group before the `\B` counts as nothing: gnt carries its flags outside
    // the source, so its body begins with the `\B` (second read, F4.1).
    let blocker = body[read(&body).leading_flags_end..].starts_with("\\B");
    if after.bar {
        body = format!("(?:{body})");
    }
    (format!("^{body}$"), blocker)
}

/// The message of a whole-sentence refusal of `pattern`, or None when the
/// pattern is written in the whole-sentence form. Byte-equal to gnt's
/// `REFUSAL_NAMES['whole-sentence']` except the pattern's spelling: gnt prints
/// `/source/flags`; gct prints the pattern as the Rust author wrote the string
/// (map question 8, the narrowest choice; decided in unit A).
pub(crate) fn whole_sentence_message(pattern: &str) -> Option<String> {
    let r = read(pattern);
    let f = faults(&r);
    if f.is_empty() {
        return None;
    }
    let (form, blocker) = whole_sentence_form(pattern);
    let blocker = if blocker {
        " The pattern begins with \\B, which looks at the text before it; in the form shown nothing comes before it, so check that the form still matches what you meant."
    } else {
        ""
    };
    Some(format!(
        "the pattern {pattern} is not written in the whole-sentence form: {}. Write it as {form}.{blocker} The pattern may still be correct; it is refused because the check reads how a pattern is written, never what it means.",
        list_of(&f)
    ))
}

#[cfg(test)]
mod tests;
