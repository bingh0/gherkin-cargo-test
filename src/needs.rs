//! Host needs (D35 to D51, D56, D76, D77, D133, D139 to D146, D165; the names
//! proposal, A2 rows 6 to 10, 13, 19, 20 and 32, A3, A4, A7).
//!
//! A scenario that cannot run on some hosts carries `@needs:<name>`; the
//! project declares each need once for each feature directory
//! (`Features::need`) with one sentence and a check that answers for this
//! host. Pure where it can be: the words, the tag rules, the declarations and
//! their answers are here; the trials are built in `lib.rs`. Every message is
//! the JavaScript runner's, word for word (D40).

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe, Location};
use std::sync::Mutex;

use crate::refusal::{self, Place, RefusalName};
use crate::ParsedFeature;

// --- The tag (D140, D141, D144) ----------------------------------------------

/// `^[a-z][a-z0-9-]*$` (D140).
fn is_need_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The need a tag names, when it is a need tag: `@needs:` and a valid name.
pub(crate) fn need_of_tag(tag: &str) -> Option<&str> {
    tag.strip_prefix("@needs:").filter(|n| is_need_name(n))
}

/// A tag that begins `@need` or `@needs` in any letter case, ends there or
/// goes on with one of the five marks, and is no need tag.
fn is_near_miss(tag: &str) -> bool {
    // Bytes: the text may hold anything after the opening, and a cut at a
    // fixed length could fall inside a character.
    let b = tag.as_bytes();
    if b.len() < 5 || !b[..5].eq_ignore_ascii_case(b"@need") {
        return false;
    }
    let rest = match b.get(5) {
        Some(b's' | b'S') => &b[6..],
        _ => &b[5..],
    };
    match rest.first() {
        None => true,
        Some(b':' | b'=' | b'(' | b'/' | b'.') => need_of_tag(tag).is_none(),
        Some(_) => false,
    }
}

/// The message for the first word of a tag line that is nearly a need tag, or
/// None: the shapes judged with no declaration known. A word with no `@` is
/// a near miss on a line that holds a need tag, and anywhere when it begins
/// `need:` or `needs:` (in lowercase only, as D144 is worded and as the
/// JavaScript runner reads it). The parser refuses any other word with no `@`
/// after this (A-22).
pub(crate) fn near_miss_on_line(words: &[&str]) -> Option<String> {
    let holds_need_tag = words.iter().any(|w| need_of_tag(w).is_some());
    words.iter().find_map(|w| {
        if !w.starts_with('@') {
            let near = holds_need_tag || w.starts_with("need:") || w.starts_with("needs:");
            return near.then(|| near_miss_message(&format!("the word {w} on this tag line")));
        }
        is_near_miss(w).then(|| near_miss_message(&format!("the tag {w}")))
    })
}

fn near_miss_message(what: &str) -> String {
    format!(
        "{what} looks like a need tag and is not one. Write a need tag as @needs: and the need's name, in lowercase letters, digits and hyphens, beginning with a letter, such as @needs:sandbox; put each tag after its own @."
    )
}

/// The need a tag of another shape nearly names: `@need-<n>` or `@needs-<n>`,
/// and `@<word>:<n>` with a word other than `needs`. A near miss only where
/// the project declares that need (D144).
fn nearly_named(tag: &str) -> [Option<&str>; 2] {
    let hyphen = tag
        .strip_prefix("@needs-")
        .or_else(|| tag.strip_prefix("@need-"));
    let other = tag
        .strip_prefix('@')
        .and_then(|t| t.split_once(':'))
        .filter(|(word, _)| !word.is_empty() && *word != "needs")
        .map(|(_, name)| name);
    [hyphen, other]
}

// --- A declaration (D42, D50, D146; A3) ----------------------------------------

/// One declared need.
pub(crate) struct Need {
    pub(crate) name: String,
    pub(crate) explanation: String,
    pub(crate) place: Place,
    check: Box<dyn Fn() -> bool>,
}

/// Where each need of this process was declared first (D146: "one need
/// declared from two places in one process is refused").
struct First {
    at: &'static Location<'static>,
    explanation: String,
    place: Place,
    /// What its check answered the first time a run asked it.
    answer: Option<bool>,
}

static DECLARED: Mutex<Option<HashMap<String, First>>> = Mutex::new(None);

/// One declaration, judged at the `.need(...)` call except for its check,
/// which only a run asks (`Host::judge`). A fault is raised here, as a refused
/// pattern is at `define`: it is on record, so the run is red and places no
/// manifest whatever the code around the call does with the panic.
///
/// A second declaration in one `Features` (`earlier`) is always refused. In
/// two `Features` of one process it is the same declaration when the call site
/// and the explanation are the same (a helper that declares for several
/// directories: D146, each directory declares what it uses), and refused
/// otherwise. The answers are compared when a run has them (`Host::judge`).
/// DECIDED IN UNIT G, for review: the JavaScript runner also compares the
/// check's source, which Rust cannot read.
#[track_caller]
pub(crate) fn declare(
    name: &str,
    explanation: &str,
    check: Box<dyn Fn() -> bool>,
    earlier: &[Need],
) -> Need {
    let at = Location::caller();
    let place = refusal::caller_place(at, "declaration");
    if !is_need_name(name) {
        let message = format!(
            "the need name \"{}\" cannot be written in a need tag. Use lowercase letters, digits and hyphens, beginning with a letter, such as \"sandbox-tool\".",
            one_line(name)
        );
        refusal::raise(RefusalName::InvalidNeedName, place, &message);
    }
    let mut words = explanation.split(crate::js_ws).filter(|w| !w.is_empty());
    let fault = match (words.next(), words.next()) {
        (None, _) => Some("has no explanation".to_string()),
        (Some(word), None) => Some(format!("is explained in one word (\"{word}\")")),
        _ => None,
    };
    if let Some(fault) = fault {
        let message = format!(
            "the need \"{name}\" {fault}. Explain it in a sentence, such as \"These scenarios start a sandbox, and this host cannot make one.\""
        );
        refusal::raise(RefusalName::UnexplainedNeed, place, &message);
    }
    let first = earlier
        .iter()
        .find(|n| n.name == name)
        .map(|n| n.place.clone())
        .or_else(|| declared_elsewhere(name, explanation, at, &place));
    if let Some(first) = first {
        let message = declared_twice(name, first);
        refusal::raise(RefusalName::DuplicateNeed, place, &message);
    }
    Need {
        name: name.to_string(),
        explanation: explanation.to_string(),
        place,
        check,
    }
}

/// The place of an earlier declaration of this need in this process that is
/// not this one; None when this is the first, or the same one again.
fn declared_elsewhere(
    name: &str,
    explanation: &str,
    at: &'static Location<'static>,
    place: &Place,
) -> Option<Place> {
    let mut declared = DECLARED.lock().unwrap_or_else(|e| e.into_inner());
    let declared = declared.get_or_insert_with(HashMap::new);
    match declared.get(name) {
        Some(first) if first.at != at || first.explanation != explanation => {
            Some(first.place.clone())
        }
        Some(_) => None,
        None => {
            let first = First {
                at,
                explanation: explanation.to_string(),
                place: place.clone(),
                answer: None,
            };
            declared.insert(name.to_string(), first);
            None
        }
    }
}

/// The text of `duplicate-need`: `first` is where the need was declared first.
fn declared_twice(name: &str, first: Place) -> String {
    let first = match first {
        Place::Line { file, line } => format!("{file}:{line}"),
        _ => "a place that could not be found".to_string(),
    };
    format!(
        "the need \"{name}\" is declared a second time; the first declaration is at {first}. A need has one declaration: keep one."
    )
}

/// Keep the first answer this process got for a need. A later one that differs
/// is a second declaration with another check (D50, D146), as in the JavaScript
/// runner: the place of the first declaration.
fn answered_otherwise(name: &str, answer: bool) -> Option<Place> {
    let mut declared = DECLARED.lock().unwrap_or_else(|e| e.into_inner());
    let first = declared.as_mut()?.get_mut(name)?;
    let kept = *first.answer.get_or_insert(answer);
    (kept != answer).then(|| first.place.clone())
}

/// A user's text inside a refusal, on one line (the JavaScript runner's
/// `oneLine`).
fn one_line(text: &str) -> String {
    text.replace("\r\n", "\\n").replace('\n', "\\n")
}

// --- This host, for one run of one directory ------------------------------------

/// A named refusal, not raised yet.
pub(crate) struct Fault {
    pub(crate) name: RefusalName,
    pub(crate) place: Place,
    pub(crate) message: String,
}

/// The declarations of one directory and this host's answers.
pub(crate) struct Host {
    dir: String,
    needs: Vec<Need>,
    /// The names of the needs whose check answered no.
    lacking: HashSet<String>,
}

/// A feature file of the directory that was read and parsed, with its place.
pub(crate) struct FileTags<'a> {
    pub(crate) file: String,
    pub(crate) parsed: &'a ParsedFeature,
}

impl Host {
    /// Ask the checks. Each is asked once for this run, and only one whose
    /// answer decides something: a need some scenario of the directory is
    /// tagged with, or every need when the host is said to have everything
    /// (`every_need_met`, D77). A check that panics has not answered
    /// (`undecided-need`), and one that answers otherwise than before in this
    /// process is `duplicate-need`; both in the order of declaration.
    ///
    /// The answers name the trials (`[unmet]`), so `--list` asks too, and so
    /// does every process of cargo-nextest.
    pub(crate) fn judge(
        dir: String,
        needs: Vec<Need>,
        every_need_met: bool,
        files: &[FileTags<'_>],
    ) -> Result<Host, Fault> {
        let used = used_names(files);
        let mut lacking = HashSet::new();
        for need in &needs {
            if !every_need_met && !used.contains(need.name.as_str()) {
                continue;
            }
            match catch_unwind(AssertUnwindSafe(|| (need.check)())) {
                Ok(answer) => {
                    if let Some(first) = answered_otherwise(&need.name, answer) {
                        return Err(Fault {
                            name: RefusalName::DuplicateNeed,
                            place: need.place.clone(),
                            message: declared_twice(&need.name, first),
                        });
                    }
                    if !answer {
                        lacking.insert(need.name.clone());
                    }
                }
                Err(panic) => {
                    return Err(Fault {
                        name: RefusalName::UndecidedNeed,
                        place: need.place.clone(),
                        message: format!(
                            "the check of the need \"{}\" raised an error: {}. A need is never taken as present or lacking on a guess. Make the check answer true or false, at once and without waiting.",
                            need.name,
                            one_line(&crate::panic_msg(panic))
                        ),
                    });
                }
            }
        }
        Ok(Host {
            dir,
            needs,
            lacking,
        })
    }

    /// `host-lacks-need`, for a host said to have everything (D77): the first
    /// need in the order of declaration whose check answered no. The caller
    /// says it after the faults of the tags, as the JavaScript runner does.
    pub(crate) fn lacks_a_need(&self) -> Option<Fault> {
        let need = self.needs.iter().find(|n| self.lacking.contains(&n.name))?;
        Some(Fault {
            name: RefusalName::HostLacksNeed,
            place: need.place.clone(),
            message: format!(
                "this host is declared to have every need, and the check of the need \"{}\" answered no. Give the host what it lacks, or stop declaring that it has every need.",
                need.name
            ),
        })
    }

    fn declares(&self, name: &str) -> bool {
        self.needs.iter().any(|n| n.name == name)
    }

    fn is_nearly_declared(&self, tag: &str) -> bool {
        nearly_named(tag)
            .into_iter()
            .flatten()
            .any(|n| self.declares(n))
    }

    /// The refusal of a whole file that holds a tag nearly that of a declared
    /// need (D144; the parser cannot see a declaration, so it is judged here):
    /// the line and the fault. The fault is the file's first of a tag, which
    /// may be an undeclared need above the near miss (D61).
    pub(crate) fn refused_file(&self, parsed: &ParsedFeature) -> Option<(usize, Fault)> {
        if !parsed
            .tag_lines
            .iter()
            .any(|t| self.is_nearly_declared(&t.tag))
        {
            return None;
        }
        parsed.tag_lines.iter().find_map(|t| {
            let (name, message) = if self.is_nearly_declared(&t.tag) {
                let message = near_miss_message(&format!("the tag {}", t.tag));
                (RefusalName::NearMissNeedTag, message)
            } else {
                let need = need_of_tag(&t.tag).filter(|n| !self.declares(n))?;
                (RefusalName::UndeclaredNeed, self.not_declared(need))
            };
            let place = Place::Unplaced;
            Some((
                t.line,
                Fault {
                    name,
                    place,
                    message,
                },
            ))
        })
    }

    /// The text of `undeclared-need`.
    fn not_declared(&self, name: &str) -> String {
        let dir = &self.dir;
        format!(
            "the tag @needs:{name} names the need \"{name}\", which the needs of \"{dir}\" do not declare. Declare it there once, with a sentence and a check, or pass the existing declaration to \"{dir}\", or remove the tag."
        )
    }

    /// The first tag of the directory that names a need nobody declared here,
    /// in the order of the files and of the lines (D36, D139). A file that is
    /// refused for a near miss is left out: nothing from it is read.
    pub(crate) fn undeclared(&self, files: &[FileTags<'_>]) -> Option<Fault> {
        for f in files {
            match self.refused_file(f.parsed) {
                // The file's own trial says it: one for the folder (D61).
                Some((_, fault)) if matches!(fault.name, RefusalName::UndeclaredNeed) => {
                    return None
                }
                Some(_) => continue,
                None => {}
            }
            for t in &f.parsed.tag_lines {
                if let Some(name) = need_of_tag(&t.tag).filter(|n| !self.declares(n)) {
                    return Some(Fault {
                        name: RefusalName::UndeclaredNeed,
                        place: Place::Line {
                            file: f.file.clone(),
                            line: t.line as u32,
                        },
                        message: self.not_declared(name),
                    });
                }
            }
        }
        None
    }

    /// The first declared need that no tag of the directory names. The caller
    /// asks in a full run only (D139) and only when every file was read. Not
    /// claimed beside a near miss, which may be the very tag that is missing.
    pub(crate) fn unused(&self, files: &[FileTags<'_>]) -> Option<Fault> {
        if files.iter().any(|f| self.refused_file(f.parsed).is_some()) {
            return None;
        }
        let used = used_names(files);
        let need = self
            .needs
            .iter()
            .find(|n| !used.contains(n.name.as_str()))?;
        let (dir, name) = (&self.dir, &need.name);
        Some(Fault {
            name: RefusalName::UnusedNeed,
            place: need.place.clone(),
            message: format!(
                "the needs of \"{dir}\" declare \"{name}\", and no scenario in \"{dir}\" carries @needs:{name}. Remove it from the needs of \"{dir}\", or tag the scenarios there that need it."
            ),
        })
    }

    /// Why a scenario with a tag that names an undeclared need did not run, or
    /// None: the text of its failing test, under the refusal's name and at the
    /// scenario's place. The refusal itself is said once, by its own check
    /// trial.
    pub(crate) fn undeclared_by(&self, tags: &[String], file: &str, line: usize) -> Option<String> {
        let name = tags
            .iter()
            .filter_map(|t| need_of_tag(t))
            .find(|n| !self.declares(n))?;
        // The words are the owner's accepted draft of 2026-12-29, open until
        // the final: here and nowhere else.
        let message = format!(
            "this scenario was not run: its tag @needs:{name} names a need that the needs of \"{}\" do not declare. Declare it, or remove the tag.",
            self.dir
        );
        Some(red_line(RefusalName::UndeclaredNeed, file, line, &message))
    }

    /// The needs a scenario's tags name and this host lacks, in the order of
    /// the tags, each once (D49).
    pub(crate) fn lacked_by(&self, tags: &[String]) -> Vec<&Need> {
        let mut out: Vec<&Need> = Vec::new();
        for name in tags.iter().filter_map(|t| need_of_tag(t)) {
            if !self.lacking.contains(name) || out.iter().any(|n| n.name == name) {
                continue;
            }
            out.extend(self.needs.iter().find(|n| n.name == name));
        }
        out
    }
}

fn used_names<'a>(files: &[FileTags<'a>]) -> HashSet<&'a str> {
    files
        .iter()
        .flat_map(|f| f.parsed.tag_lines.iter())
        .filter_map(|t| need_of_tag(&t.tag))
        .collect()
}

/// The text of a failing test of a scenario that was not run, framed.
fn red_line(name: RefusalName, file: &str, line: usize, message: &str) -> String {
    let place = Place::Line {
        file: file.to_string(),
        line: u32::try_from(line).unwrap_or(u32::MAX),
    };
    crate::refusal::frame_text(name, &place, message)
}

// --- What a reader of the run sees (D41, D48, D49; A7) ------------------------------

/// A scenario this host did not run.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Unmet {
    /// The line about it, without the runner's prefix.
    pub(crate) line: String,
    /// The names of the needs this host lacks.
    pub(crate) needs: Vec<String>,
    /// The text of its failing test, where `--ignored` or `--include-ignored`
    /// starts it all the same.
    pub(crate) red: String,
}

impl Unmet {
    /// `test_name` is `<Feature> :: <title>`; `place` is the scenario's.
    pub(crate) fn new(file: &str, line: usize, test_name: &str, lacked: &[&Need]) -> Unmet {
        let sentences: Vec<String> = lacked
            .iter()
            .map(|n| {
                let stop = if n.explanation.ends_with(['.', '!', '?']) {
                    ""
                } else {
                    "."
                };
                format!("It needs {}: {}{stop}", n.name, n.explanation)
            })
            .collect();
        let (quoted, sentences) = (crate::json_string(test_name), sentences.join(" "));
        // The words of the red are the owner's accepted draft of 2026-12-29,
        // open until the final: here and nowhere else. With several needs they
        // stand as in the line of a green run, and the last sentence says "it".
        let red = format!(
            "{quoted} was not run: it needs what this host lacks, and --ignored and --include-ignored do not change that. {sentences} Run it on a host that has it, or leave the flag out."
        );
        Unmet {
            line: format!("{file}:{line}: unmet: {quoted} was not run on this host. {sentences}"),
            needs: lacked.iter().map(|n| n.name.clone()).collect(),
            red: red_line(RefusalName::UnmetScenario, file, line, &red),
        }
    }
}

/// What selected the scenarios of an all-unmet run.
pub(crate) enum Under<'a> {
    Nothing,
    Filter(&'a str),
    /// A selection with no name filter (`--skip` alone).
    Skips,
}

/// The framed text of `all-unmet` (D48), without the runner's prefix: `unmet`
/// are the scenarios the run reached; `rest` says that the directory holds
/// others, which the selection or a tag left out.
pub(crate) fn all_unmet(dir: &str, under: Under<'_>, unmet: &[&Unmet], rest: bool) -> String {
    let mut needs: Vec<&str> = Vec::new();
    let mut seen = HashSet::new();
    for name in unmet.iter().flat_map(|u| &u.needs) {
        if seen.insert(name) {
            needs.push(name);
        }
    }
    let needs = needs.join(", ");
    let message = format!(
        "no scenario ran in {}{}: {} scenario(s) need what this host lacks ({needs}){}. A run in which nothing ran is never green. Run it on a host that has {needs}, or choose other scenarios.",
        crate::json_string(dir),
        match under {
            Under::Nothing => String::new(),
            Under::Filter(f) => format!(" under the name filter \"{f}\""),
            Under::Skips => " under the name filter".to_string(),
        },
        unmet.len(),
        if rest { " and the rest are skipped" } else { "" }
    );
    refusal::frame_text(RefusalName::AllUnmet, &Place::Unplaced, &message)
}
