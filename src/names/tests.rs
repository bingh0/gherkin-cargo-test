// Unit tests of the name check. What a real run does with a collision (the
// failing trial, the record, no scenario running, the manifest) is proved
// through child processes in tests/features-0.13.rs.

use super::*;

fn file(path: &str, feature: &str, feature_line: usize, titles: &[(&str, usize)]) -> NameFacts {
    NameFacts {
        file: path.to_string(),
        feature: feature.to_string(),
        feature_line,
        tests: titles
            .iter()
            .map(|(t, line)| TestFacts {
                title: t.to_string(),
                name: format!("{feature} :: {t}"),
                line: *line,
            })
            .collect(),
    }
}

fn text(c: &Collision) -> String {
    crate::refusal::frame_text(c.name, &c.place, &c.message)
}

#[test]
fn one_feature_name_in_two_files_names_both_files_and_lines() {
    let c = collision(vec![
        file("features/tally.feature", "Counter", 3, &[("t", 5)]),
        file("features/counter.feature", "Counter", 1, &[("u", 4)]),
    ])
    .expect("a collision");
    assert_eq!(c.name, RefusalName::DuplicateFeatureName);
    assert_eq!(
        text(&c),
        "features/counter.feature:1: error[duplicate-feature-name]: the feature name \"Counter\" is also declared by features/tally.feature:3. Give each feature file in a folder a name of its own."
    );
}

#[test]
fn with_three_files_of_one_name_the_first_two_are_named() {
    let c = collision(vec![
        file("f/c.feature", "N", 1, &[]),
        file("f/a.feature", "N", 1, &[]),
        file("f/b.feature", "N", 2, &[]),
    ])
    .expect("a collision");
    assert_eq!(
        text(&c),
        "f/a.feature:1: error[duplicate-feature-name]: the feature name \"N\" is also declared by f/b.feature:2. Give each feature file in a folder a name of its own."
    );
}

#[test]
fn names_are_compared_as_written() {
    assert!(collision(vec![
        file("f/a.feature", "Counter", 1, &[("t", 2)]),
        file("f/b.feature", "counter", 1, &[("t", 2)]),
        file("f/c.feature", "Counter ", 1, &[("t", 2)]),
        file("f/d.feature", "Coun\u{74}er2", 1, &[("t", 2)]),
    ])
    .is_none());
}

#[test]
fn files_are_ordered_by_code_point_of_the_path() {
    // "Z" (U+005A) sorts before "a" (U+0061); "é" (U+00E9) after both.
    let c = collision(vec![
        file("f/\u{e9}.feature", "N", 1, &[]),
        file("f/a.feature", "N", 1, &[]),
        file("f/Z.feature", "N", 1, &[]),
    ])
    .expect("a collision");
    assert!(text(&c).starts_with("f/Z.feature:1: "), "{}", text(&c));
    assert!(
        text(&c).contains("declared by f/a.feature:1."),
        "{}",
        text(&c)
    );
}

#[test]
fn two_scenarios_of_one_test_name_across_two_files_are_refused() {
    let c = collision(vec![
        file(
            "features/totals.feature",
            "Counter :: totals",
            1,
            &[("a total is shown", 3)],
        ),
        file(
            "features/counter.feature",
            "Counter",
            1,
            &[("totals :: a total is shown", 4)],
        ),
    ])
    .expect("a collision");
    assert_eq!(c.name, RefusalName::DuplicateTestName);
    assert_eq!(
        text(&c),
        "features/counter.feature:4: error[duplicate-test-name]: the scenario \"totals :: a total is shown\" has the test name \"Counter :: totals :: a total is shown\", which the scenario \"a total is shown\" at features/totals.feature:3 also has. A test name points at one scenario; rename one of them, avoiding \" :: \" inside a feature name or title."
    );
}

#[test]
fn a_feature_name_collision_outranks_a_test_name_collision() {
    let c = collision(vec![
        file("f/a.feature", "A", 1, &[("x :: y", 2)]),
        file("f/b.feature", "A :: x", 1, &[("y", 2)]),
        file("f/c.feature", "A", 1, &[]),
    ])
    .expect("a collision");
    assert_eq!(c.name, RefusalName::DuplicateFeatureName);
}

#[test]
fn a_title_used_twice_in_one_file_is_not_this_check() {
    assert!(collision(vec![file("f/a.feature", "A", 1, &[("t", 2), ("t", 5)])]).is_none());
}

#[test]
fn outline_rows_collide_by_their_expanded_names() {
    // An outline row's title is "<outline title> [n]" at the outline's line.
    let c = collision(vec![
        file("f/a.feature", "A :: o", 1, &[("x [1]", 3)]),
        file(
            "f/b.feature",
            "A",
            1,
            &[("o :: x [2]", 4), ("o :: x [1]", 4)],
        ),
    ])
    .expect("a collision");
    assert_eq!(c.name, RefusalName::DuplicateTestName);
    assert!(text(&c).starts_with("f/a.feature:3: "), "{}", text(&c));
    assert!(
        text(&c).contains("at f/b.feature:4 also has"),
        "{}",
        text(&c)
    );
}

#[test]
fn a_long_input_is_one_linear_pass() {
    // 20,000 files of distinct names with 20 scenarios each: a quadratic
    // check would not finish.
    let facts: Vec<NameFacts> = (0..20_000)
        .map(|i| {
            let titles: Vec<(String, usize)> = (0..20).map(|k| (format!("t{k}"), k + 2)).collect();
            let refs: Vec<(&str, usize)> = titles.iter().map(|(t, l)| (t.as_str(), *l)).collect();
            file(&format!("f/{i:05}.feature"), &format!("F{i}"), 1, &refs)
        })
        .collect();
    assert!(collision(facts).is_none());
}

/// cargo-nextest tells the trials apart by the name the harness lists, label
/// included: a feature named like a label would hide its scenario behind a
/// parked one.
#[test]
fn a_name_that_begins_with_a_label_and_ends_as_another_is_refused() {
    for label in ["unbound", "unmet", "skip", "todo"] {
        let labelled = format!("[{label}] Pay");
        let c = collision(vec![
            file("f/a.feature", &labelled, 1, &[("refund", 4)]),
            file("f/b.feature", "Pay", 1, &[("refund", 3)]),
        ])
        .expect("a collision");
        assert_eq!(
            text(&c),
            format!("f/a.feature:4: error[duplicate-test-name]: the scenario \"refund\" has the test name \"[{label}] Pay :: refund\", which the scenario \"refund\" at f/b.feature:3 also has. A test name points at one scenario; rename one of them, avoiding \" :: \" inside a feature name or title.")
        );
        // The place is the first file's, whichever of the two has the label.
        let c = collision(vec![
            file("f/b.feature", &labelled, 1, &[("refund", 4)]),
            file("f/a.feature", "Pay", 1, &[("refund", 3)]),
        ])
        .expect("a collision");
        assert!(
            text(&c).starts_with("f/a.feature:3: ")
                && text(&c).contains(&format!("test name \"[{label}] Pay :: refund\""))
                && text(&c).contains("at f/b.feature:4 also has."),
            "{}",
            text(&c)
        );
    }
    // No partner, another word in brackets, or no space: two names.
    for feature in [
        "[skip] Pay",
        "[later] Pay",
        "[skip]Pay",
        "[skip] [skip] Pay",
    ] {
        let other = if feature == "[skip] Pay" {
            "Paid"
        } else {
            "Pay"
        };
        assert!(
            collision(vec![
                file("f/a.feature", feature, 1, &[("refund", 4)]),
                file("f/b.feature", other, 1, &[("refund", 3)]),
            ])
            .is_none(),
            "{feature}"
        );
    }
}

/// Every scenario of a file is looked at, not its first only, and the message
/// names each one by its own title.
#[test]
fn a_label_pair_is_found_in_a_later_scenario_and_names_both_titles() {
    let c = collision(vec![
        file(
            "f/a.feature",
            "[skip] Pay",
            1,
            &[("other", 2), ("x :: refund", 4)],
        ),
        file("f/b.feature", "Pay :: x", 1, &[("refund", 3)]),
    ])
    .expect("a collision");
    assert_eq!(
        text(&c),
        "f/a.feature:4: error[duplicate-test-name]: the scenario \"x :: refund\" has the test name \"[skip] Pay :: x :: refund\", which the scenario \"refund\" at f/b.feature:3 also has. A test name points at one scenario; rename one of them, avoiding \" :: \" inside a feature name or title."
    );
}

/// Two equal test names are said before a pair that a label makes equal,
/// whatever the order of the files.
#[test]
fn two_equal_names_are_said_before_a_pair_made_by_a_label() {
    let c = collision(vec![
        file("f/a.feature", "[skip] Pay", 1, &[("refund", 4)]),
        file("f/b.feature", "Pay", 1, &[("refund", 3)]),
        file("f/c.feature", "Q :: r", 1, &[("s", 5)]),
        file("f/d.feature", "Q", 1, &[("r :: s", 6)]),
    ])
    .expect("a collision");
    assert!(text(&c).starts_with("f/c.feature:5: "), "{}", text(&c));
}

/// The label pair is found by the words in `LABELS`: each kind the runner puts
/// before a test's name must be among them.
#[test]
fn every_kind_the_runner_puts_on_a_trial_is_among_the_labels() {
    let mut kinds: Vec<&str> = include_str!("../lib.rs")
        .split(".with_kind(\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    let mut labels = LABELS.to_vec();
    labels.sort_unstable();
    assert_eq!(kinds, labels);
}
