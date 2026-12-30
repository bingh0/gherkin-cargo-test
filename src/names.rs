//! Names that collide in one folder (D96, D145; the names proposal, part A2
//! rows 12 and 34).
//!
//! Two feature files of one folder that declare one feature name are refused
//! under `duplicate-feature-name`; two scenarios of different files that would
//! get one test name (`<Feature> :: <title>`; an outline row's is its expanded
//! name) are refused under `duplicate-test-name`. Pure: this module reads
//! nothing and records nothing; in `lib.rs` `name_collision` gathers the facts
//! and `Features::build` puts the answer on record.
//!
//! Only SCENARIOS count for `duplicate-test-name` (D145 says "two scenarios").
//! The runner's own check trials (`<file stem> :: parses` and the like) share
//! the namespace of scenario names and are not compared: see
//! `tests/features-0.13.rs`, which shows what a scenario named like one does,
//! and the hand-over's questions for the owner.
//!
//! The words are the JavaScript runner's, byte for byte, including its
//! addition to the approved template of A2 row 34 (the other scenario's title).

use crate::refusal::{Place, RefusalName};
use std::collections::HashMap;

/// One scenario as the check sees it.
pub(crate) struct TestFacts {
    /// The title as written (an outline row's is the expanded title).
    pub(crate) title: String,
    /// The test name, `<Feature> :: <title>`.
    pub(crate) name: String,
    pub(crate) line: usize,
}

/// One parsed feature file as the check sees it.
pub(crate) struct NameFacts {
    /// The file's place text: relative to the package folder, with `/`.
    pub(crate) file: String,
    pub(crate) feature: String,
    pub(crate) feature_line: usize,
    pub(crate) tests: Vec<TestFacts>,
}

/// A name refusal: its name, its place, its message.
pub(crate) struct Collision {
    pub(crate) name: RefusalName,
    pub(crate) place: Place,
    pub(crate) message: String,
}

fn line_place(file: &str, line: usize) -> Place {
    Place::Line {
        file: file.to_string(),
        line: u32::try_from(line).unwrap_or(u32::MAX),
    }
}

/// `file:line`, as the place of a refusal reads.
fn place_text(file: &str, line: usize) -> String {
    format!("{file}:{line}")
}

/// The one cross-file naming refusal of a folder, or None. Files are taken in
/// code-point order of their path (a Rust string compares by bytes, which is
/// code-point order for UTF-8), so the first of a pair is the same on every
/// system; the refusal's place is the first, the other is named in its words.
/// A name made equal by a label (below) is judged after the equal names.
/// With three files of one name, the first two are named. A feature-name
/// collision outranks a test-name one. A title used twice in ONE file is the
/// older `duplicate-title` rule, not this one. Linear in the input: two hash
/// maps, one pass each, and one for the labels.
pub(crate) fn collision(mut facts: Vec<NameFacts>) -> Option<Collision> {
    facts.sort_by(|a, b| a.file.cmp(&b.file));
    let mut by_feature: HashMap<&str, &NameFacts> = HashMap::new();
    for f in &facts {
        match by_feature.get(f.feature.as_str()) {
            None => {
                by_feature.insert(f.feature.as_str(), f);
            }
            Some(first) => {
                return Some(Collision {
                    name: RefusalName::DuplicateFeatureName,
                    place: line_place(&first.file, first.feature_line),
                    message: duplicate_feature_name_message(
                        &f.feature,
                        &place_text(&f.file, f.feature_line),
                    ),
                });
            }
        }
    }
    let mut by_test: HashMap<&str, (&NameFacts, &TestFacts)> = HashMap::new();
    for f in &facts {
        for t in &f.tests {
            match by_test.get(t.name.as_str()) {
                None => {
                    by_test.insert(t.name.as_str(), (f, t));
                }
                // One file: the duplicate-title rule's.
                // (By identity: two files whose names are not UTF-8 can print as one text.)
                Some((first_file, _)) if std::ptr::eq(*first_file, f) => {}
                Some((first_file, first)) => {
                    return Some(Collision {
                        name: RefusalName::DuplicateTestName,
                        place: line_place(&first_file.file, first.line),
                        message: duplicate_test_name_message(
                            &first.title,
                            &t.name,
                            &place_text(&f.file, t.line),
                            &t.title,
                        ),
                    });
                }
            }
        }
    }
    label_collision(&facts, &by_test)
}

/// The labels the runner puts before a test's name (`[skip] Pay :: refund`).
const LABELS: [&str; 4] = ["unbound", "unmet", "skip", "todo"];

/// A scenario whose name begins with a label and goes on as another
/// scenario's name can share its test name, and cargo-nextest then runs one of
/// the two in place of both (the owner, 2026-12-29; D145). Read from the names
/// alone, whatever label the other one carries on this host, so that every
/// host answers alike. The words are those of two equal names.
fn label_collision<'a>(
    facts: &'a [NameFacts],
    by_test: &HashMap<&str, (&'a NameFacts, &'a TestFacts)>,
) -> Option<Collision> {
    for f in facts {
        for t in &f.tests {
            let rest = t.name.strip_prefix('[').and_then(|after| {
                LABELS
                    .iter()
                    .find_map(|label| after.strip_prefix(label)?.strip_prefix("] "))
            });
            let Some(&(g, u)) = rest.and_then(|rest| by_test.get(rest)) else {
                continue;
            };
            let (mut first, mut other) = ((f, t), (g, u));
            if (&g.file, u.line) < (&f.file, t.line) {
                std::mem::swap(&mut first, &mut other);
            }
            return Some(Collision {
                name: RefusalName::DuplicateTestName,
                place: line_place(&first.0.file, first.1.line),
                message: duplicate_test_name_message(
                    &first.1.title,
                    &t.name,
                    &place_text(&other.0.file, other.1.line),
                    &other.1.title,
                ),
            });
        }
    }
    None
}

/// gnt's text for `duplicate-feature-name`, byte for byte.
fn duplicate_feature_name_message(name: &str, other: &str) -> String {
    format!(
        "the feature name \"{name}\" is also declared by {other}. Give each feature file in a folder a name of its own."
    )
}

/// gnt's BUILT text for `duplicate-test-name`: A2 row 34 plus the other
/// scenario's title (decided by gnt's unit 6; copied here, and listed as a
/// question for the owner in the hand-over).
fn duplicate_test_name_message(
    title: &str,
    test_name: &str,
    other: &str,
    other_title: &str,
) -> String {
    format!(
        "the scenario \"{title}\" has the test name \"{test_name}\", which the scenario \"{other_title}\" at {other} also has. A test name points at one scenario; rename one of them, avoiding \" :: \" inside a feature name or title."
    )
}

#[cfg(test)]
mod tests;
