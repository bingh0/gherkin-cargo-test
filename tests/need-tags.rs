//! The parser's and the linter's part of a need tag (D140, D141, D144; the
//! names proposal, row 13): what is refused before any declaration is known,
//! in the JavaScript runner's words.

use gherkin_cargo_test::{lint_feature, lint_feature_strict, parse_feature};
use std::process::Command;

fn with_tag_line(line: &str) -> String {
    format!(
        "Feature: Sandboxed runs\n\n  {line}\n  Scenario: a sandboxed run is confined\n    Given a sandbox\n    Then the write is refused\n"
    )
}

/// The sentence of the refusal, as the JavaScript runner builds it.
fn sentence(what: &str) -> String {
    format!(
        "{what} looks like a need tag and is not one. Write a need tag as @needs: and the need's name, in lowercase letters, digits and hyphens, beginning with a letter, such as @needs:sandbox; put each tag after its own @."
    )
}

/// Every shape the parser judges alone: the tag line, and what the message names.
const REFUSED: &[(&str, &str)] = &[
    ("@need:sandbox", "the tag @need:sandbox"),
    ("@Needs:sandbox", "the tag @Needs:sandbox"),
    ("@NEEDS:sandbox", "the tag @NEEDS:sandbox"),
    ("@needs:Sandbox", "the tag @needs:Sandbox"),
    ("@needs:", "the tag @needs:"),
    ("@needs:-a", "the tag @needs:-a"),
    ("@needs:1a", "the tag @needs:1a"),
    ("@needs:a_b", "the tag @needs:a_b"),
    ("@needs:caf\u{e9}", "the tag @needs:caf\u{e9}"),
    ("@needs=sandbox", "the tag @needs=sandbox"),
    ("@needs(sandbox)", "the tag @needs(sandbox)"),
    ("@needs/sandbox", "the tag @needs/sandbox"),
    ("@need.sandbox", "the tag @need.sandbox"),
    ("@needs", "the tag @needs"),
    ("@need", "the tag @need"),
    ("@NEED", "the tag @NEED"),
    ("@needs sandbox", "the tag @needs"),
    (
        "@needs:sandbox windows",
        "the word windows on this tag line",
    ),
    (
        "@smoke needs:sandbox",
        "the word needs:sandbox on this tag line",
    ),
    (
        "@smoke need:sandbox",
        "the word need:sandbox on this tag line",
    ),
    (
        "@smoke word @needs:sandbox",
        "the word word on this tag line",
    ),
    ("@smoke\t@need:x\t@Needs:y", "the tag @need:x"),
];

/// Tags and words the parser leaves alone.
const ACCEPTED: &[&str] = &[
    "@needs:sandbox",
    "@needs:sandbox-tool @needs:a1 @needs:a-",
    "@needs-review",
    "@need-sandbox",
    "@requires:sandbox",
    "@needsy",
    "@needless:x",
    "@neeed:x",
];

#[test]
fn a_near_miss_of_a_need_tag_is_refused_with_its_place_and_the_fix() {
    for (line, what) in REFUSED {
        let e = parse_feature(&with_tag_line(line), "features/sandbox.feature")
            .expect_err(&format!("{line} is refused"));
        assert_eq!(
            e.to_string(),
            format!(
                "features/sandbox.feature:3: error[near-miss-need-tag]: {}",
                sentence(what)
            ),
            "{line}"
        );
        assert_eq!((e.rule, e.line), ("near-miss-need-tag", 3), "{line}");
    }
}

#[test]
fn a_need_tag_and_an_ordinary_tag_are_left_alone() {
    for line in ACCEPTED {
        let parsed = parse_feature(&with_tag_line(line), "f.feature")
            .unwrap_or_else(|e| panic!("{line}: {e}"));
        let expected: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(parsed.scenarios[0].tags, expected, "{line}");
        assert!(lint_feature(&with_tag_line(line), "f.feature").is_empty());
    }
}

#[test]
fn the_place_is_the_tag_line_whatever_the_tag_stands_above() {
    for (text, line) in [
        ("@smoke\n@needs\nFeature: F\n  Scenario: s\n    Then x is 1\n", 2),
        (
            "Feature: F\n  @needs=a\n  Scenario Outline: s <a>\n    Then x is <a>\n    Examples:\n      | a |\n      | 1 |\n",
            2,
        ),
        (
            "Feature: F\r\n  Scenario: s\r\n    Then x is 1\r\n\r\n  @need\r\n  Scenario: t\r\n    Then x is 2\r\n",
            5,
        ),
    ] {
        let e = parse_feature(text, "f.feature").expect_err("refused");
        assert_eq!((e.rule, e.line), ("near-miss-need-tag", line), "{text}");
    }
}

#[test]
fn the_older_near_miss_of_a_line_keeps_its_words_and_comes_first() {
    let e = parse_feature(&with_tag_line("@needs @Skip"), "f.feature").expect_err("refused");
    assert_eq!(e.rule, "dialect");
    assert!(e.to_string().contains("tag @Skip looks like @skip"), "{e}");
}

#[test]
fn the_parse_keeps_the_line_of_every_tag() {
    let text = "@a @needs:x\n@b\nFeature: F\n  Scenario: s\n    Then x is 1\n\n  # a comment\n  @needs:y\n\n  Scenario Outline: t <a>\n    Then x is <a>\n    Examples:\n      | a |\n      | 1 |\n      | 2 |\n";
    let parsed = parse_feature(text, "f.feature").expect("parses");
    let seen: Vec<(&str, usize)> = parsed
        .tag_lines
        .iter()
        .map(|t| (t.tag.as_str(), t.line))
        .collect();
    assert_eq!(
        seen,
        [("@a", 1), ("@needs:x", 1), ("@b", 2), ("@needs:y", 8)]
    );
}

#[test]
fn the_linter_reports_the_same_refusal_as_a_rule_of_its_own() {
    for (line, what) in REFUSED {
        for findings in [
            lint_feature(&with_tag_line(line), "f.feature"),
            lint_feature_strict(&with_tag_line(line), "f.feature"),
        ] {
            assert_eq!(findings.len(), 1, "{line}: {findings:?}");
            assert_eq!(findings[0].rule.as_str(), "near-miss-need-tag", "{line}");
            assert_eq!(findings[0].severity.as_str(), "error", "{line}");
            assert_eq!(findings[0].line, 3, "{line}");
            assert_eq!(findings[0].message, sentence(what), "{line}");
        }
    }
}

#[test]
fn the_lint_command_prints_the_refusal_once_and_fails() {
    let dir = std::env::temp_dir().join(format!("gct-need-tags-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the folder is made");
    let file = dir.join("sandbox.feature");
    std::fs::write(&file, with_tag_line("@needs:Sandbox")).expect("the file is written");
    let out = Command::new(env!("CARGO_BIN_EXE_gct-lint"))
        .arg(&file)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CLAUDECODE")
        .output()
        .expect("the lint command runs");
    let _ = std::fs::remove_dir_all(&dir);
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert_eq!(all.matches("near-miss-need-tag").count(), 1, "{all}");
    assert_eq!(all.matches("sandbox.feature:3").count(), 1, "{all}");
    assert!(all.contains(&sentence("the tag @needs:Sandbox")), "{all}");
}

/// Y1 (A-22, ruled 2026-12-29): the tags of a tag line end at the first word
/// that begins with `#`, and the rest is a comment. The line, and its tags.
const COMMENTED: &[(&str, &[&str])] = &[
    ("@smoke # @skip was here once", &["@smoke"]),
    ("@smoke # a note", &["@smoke"]),
    ("@smoke @slow # a note", &["@smoke", "@slow"]),
    ("@smoke #", &["@smoke"]),
    ("@smoke #@skip", &["@smoke"]),
    ("@smoke ##", &["@smoke"]),
    ("@smoke\t#\ta note", &["@smoke"]),
    ("@skip # @todo @only", &["@skip"]),
    ("@smoke # @Skip", &["@smoke"]),
    ("@smoke # @needs needs:sandbox", &["@smoke"]),
    ("@needs:sandbox # note", &["@needs:sandbox"]),
    ("@needs:sandbox # @needs:other windows", &["@needs:sandbox"]),
    // A `#` inside a tag begins no comment: it is part of the tag, as before.
    ("@a#b", &["@a#b"]),
    ("@smoke# @slow", &["@smoke#", "@slow"]),
    ("@smoke  @slow \t # note", &["@smoke", "@slow"]),
];

#[test]
fn a_hash_after_a_tag_begins_a_comment() {
    for (line, tags) in COMMENTED {
        for ending in ["\n", "\r\n"] {
            let text = with_tag_line(line).replace('\n', ending);
            let parsed =
                parse_feature(&text, "f.feature").unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(parsed.scenarios[0].tags, *tags, "{line}");
            let seen: Vec<(&str, usize)> = parsed
                .tag_lines
                .iter()
                .map(|t| (t.tag.as_str(), t.line))
                .collect();
            let expected: Vec<(&str, usize)> = tags.iter().map(|t| (*t, 3)).collect();
            assert_eq!(seen, expected, "{line}");
            assert!(lint_feature(&text, "f.feature").is_empty(), "{line}");
        }
    }
}

/// The sentence of the refusal of a word with no `@` (one text with the
/// JavaScript runner).
fn not_a_tag(word: &str) -> String {
    format!(
        "the word {word} on this tag line is not a tag — a line that begins with @ holds only tags, each with its own @; begin a line of prose with another word"
    )
}

/// Y2: a word with no `@` refuses the file, in every project. The line, and the
/// word named: the first one.
const NOT_TAGS: &[(&str, &str)] = &[
    ("@smoke review", "review"),
    ("@smoke Needs:sandbox", "Needs:sandbox"),
    ("@skip this one fails on Mondays", "this"),
    ("@smoke slow @wide", "slow"),
    ("@smoke @wide slow", "slow"),
    ("@smoke a#b # note", "a#b"),
    ("@smoke slow#", "slow#"),
    ("@smoke\tslow", "slow"),
];

#[test]
fn a_word_with_no_at_sign_on_a_tag_line_refuses_the_file() {
    for (line, word) in NOT_TAGS {
        for ending in ["\n", "\r\n"] {
            let text = with_tag_line(line).replace('\n', ending);
            let e = parse_feature(&text, "features/sandbox.feature")
                .expect_err(&format!("{line} is refused"));
            assert_eq!(
                e.to_string(),
                format!("features/sandbox.feature:3: {}", not_a_tag(word)),
                "{line}"
            );
            assert_eq!((e.rule, e.line), ("dialect", 3), "{line}");
            for findings in [
                lint_feature(&text, "f.feature"),
                lint_feature_strict(&text, "f.feature"),
            ] {
                assert_eq!(findings.len(), 1, "{line}: {findings:?}");
                assert_eq!(findings[0].rule.as_str(), "dialect", "{line}");
                assert_eq!(findings[0].severity.as_str(), "error", "{line}");
                assert_eq!(findings[0].line, 3, "{line}");
                assert_eq!(findings[0].message, not_a_tag(word), "{line}");
            }
        }
    }
}

/// The older refusals of a tag line are said first, wherever the plain word
/// stands on the line.
#[test]
fn a_near_miss_is_said_before_a_word_with_no_at_sign() {
    let e = parse_feature(&with_tag_line("@smoke word needs:x"), "f.feature").expect_err("refused");
    assert_eq!(e.rule, "near-miss-need-tag");
    assert!(e.to_string().contains("the word needs:x"), "{e}");
    let e = parse_feature(&with_tag_line("@smoke word @Skip"), "f.feature").expect_err("refused");
    assert!(e.to_string().contains("tag @Skip looks like @skip"), "{e}");
    let e = parse_feature(&with_tag_line("@smoke word @needs"), "f.feature").expect_err("refused");
    assert_eq!(e.rule, "near-miss-need-tag");
    assert!(e.to_string().contains("the tag @needs "), "{e}");
}

/// Y1, Y2: a tag line below another one is read like the first, and of two
/// faulty tag lines the earlier one is said.
#[test]
fn each_tag_line_of_a_stack_is_judged_as_it_is_read() {
    let parsed = parse_feature(&with_tag_line("@a\n  @b # @skip"), "f.feature").expect("accepted");
    assert_eq!(parsed.scenarios[0].tags, ["@a", "@b"]);
    for (lines, at, word) in [
        ("@a\n  @skip review", 4, "review"),
        ("@smoke first\n  @smoke second", 3, "first"),
        ("@smoke first\n  @needs:Sandbox", 3, "first"),
    ] {
        let e = parse_feature(&with_tag_line(lines), "f.feature").expect_err(lines);
        assert_eq!(
            e.to_string(),
            format!("f.feature:{at}: {}", not_a_tag(word))
        );
    }
}

/// Y1, Y2: a tag line is read alike wherever it may stand: above `Feature:`,
/// above a scenario outline, and after one. Any word with no `@` is refused,
/// whatever it begins with.
#[test]
fn a_tag_line_is_read_alike_wherever_it_stands() {
    const OUTLINE: &str =
        "  Scenario Outline: o\n    Then <x>\n    Examples:\n      | x |\n      | 1 |\n";
    type Text = fn(&str) -> String;
    let texts: [(usize, Text); 3] = [
        (1, |l| {
            format!("{l}\nFeature: F\n  Scenario: s\n    Then b\n")
        }),
        (2, |l| format!("Feature: F\n  {l}\n{OUTLINE}")),
        (7, |l| {
            format!("Feature: F\n{OUTLINE}  {l}\n  Scenario: s\n    Then b\n")
        }),
    ];
    for (at, text) in texts {
        let parsed = parse_feature(&text("@smoke # @skip"), "f.feature").expect("accepted");
        assert_eq!(
            parsed.scenarios.last().unwrap().tags,
            ["@smoke"],
            "line {at}"
        );
        for word in ["review", "(slow)", "1", "|", "-"] {
            let e = parse_feature(&text(&format!("@smoke {word}")), "f.feature").expect_err(word);
            assert_eq!(
                e.to_string(),
                format!("f.feature:{at}: {}", not_a_tag(word))
            );
        }
    }
}

/// A comment of a million words and a tag line that ends in a million plain
/// words are each read in one pass.
#[test]
fn a_very_long_comment_and_very_many_plain_words_are_read_in_one_pass() {
    let started = std::time::Instant::now();
    let comment = format!("@a # {}", "w ".repeat(1_000_000));
    assert!(parse_feature(&with_tag_line(&comment), "f.feature").is_ok());
    let words = format!("{}{}", "@a ".repeat(1_000_000), "w ".repeat(1_000_000));
    assert!(parse_feature(&with_tag_line(&words), "f.feature").is_err());
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

/// A line of a million words is read in one pass (the rule of the build: no
/// quadratic pattern on a long line).
#[test]
fn a_very_long_tag_line_is_read_in_one_pass() {
    let mut line = "@a ".repeat(1_000_000);
    line.push_str("@needs:sandbox");
    let started = std::time::Instant::now();
    assert!(parse_feature(&with_tag_line(&line), "f.feature").is_ok());
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}
