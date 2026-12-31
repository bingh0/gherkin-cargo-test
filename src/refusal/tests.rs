// Unit tests of the refusal frame and of the whole-sentence reading. What a
// real run does with a refusal (the stop, the record, the manifest, the place
// cargo gives) is proved through child processes in tests/refusal-frame.rs and
// tests/features-0.13.rs.

use super::*;
use std::collections::HashSet;
use std::path::Path;

const TAIL: &str = "The pattern may still be correct; it is refused because the check reads how a pattern is written, never what it means.";

// --- Names -------------------------------------------------------------------

/// The names in the first column of the table that follows the line
/// `heading` in `text`, up to the next heading.
fn names_in_the_table_under(text: &str, heading: &str) -> Vec<String> {
    let mut lines = text.lines().skip_while(|l| *l != heading).skip(1);
    assert!(text.lines().any(|l| l == heading), "no heading {heading:?}");
    let mut names = Vec::new();
    for line in lines.by_ref() {
        if line.starts_with('#') {
            break;
        }
        if let Some(rest) = line.strip_prefix("| `") {
            let (name, _) = rest.split_once('`').expect("a name in code marks");
            names.push(name.to_string());
        }
    }
    names
}

/// The two texts a user reads, the README's table and the upgrade section of
/// the release notes, name every refusal this runner prints, each once, and
/// name no other; and wherever either file writes `error[<name>]`, the name is
/// one this runner prints. A name removed from the enum or misspelled in a
/// text turns this red, and so does one added to the enum: the next test holds
/// that `ALL` has it.
#[test]
fn the_readme_and_the_release_notes_name_every_refusal_and_no_other() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let printed: Vec<&str> = RefusalName::ALL.iter().map(|n| n.as_str()).collect();
    for (file, heading) in [
        ("README.md", "## Named refusals"),
        (
            "docs/release-notes-0.13.0.md",
            "### Every new refusal, its message and its fix",
        ),
    ] {
        let text = std::fs::read_to_string(root.join(file)).expect(file);
        let named = names_in_the_table_under(&text, heading);
        let missing: Vec<&&str> = printed
            .iter()
            .filter(|n| !named.iter().any(|m| m == *n))
            .collect();
        let unknown: Vec<&String> = named
            .iter()
            .filter(|n| !printed.contains(&n.as_str()))
            .collect();
        assert!(
            missing.is_empty() && unknown.is_empty() && named.len() == printed.len(),
            "{file}, the table under {heading:?}: not named {missing:?}; named and not printed by this runner {unknown:?}; {} rows for {} names",
            named.len(),
            printed.len()
        );
        for (at, _) in text.match_indices("error[") {
            let rest = &text[at + "error[".len()..];
            let Some((name, _)) = rest.split_once(']') else {
                continue;
            };
            // `error[<name>]` is the form itself, and the pattern a tool
            // matches is written `error\[...`, which this search does not meet.
            if name == "<name>" {
                continue;
            }
            assert!(
                printed.contains(&name),
                "{file} writes error[{name}], which this runner does not print"
            );
        }
    }
}

/// `RefusalName::ALL` is written by hand, and the tests of this file read it:
/// a variant left out of it would escape them all. The enum's own lines in
/// the source are the witness.
#[test]
fn all_holds_every_variant_of_the_enum() {
    // The source as a checkout has it, with either line end (Windows: CRLF).
    let source = include_str!("../refusal.rs").replace("\r\n", "\n");
    let all: Vec<String> = RefusalName::ALL.iter().map(|n| format!("{n:?}")).collect();
    for source in [source.replace('\n', "\r\n"), source] {
        assert_eq!(
            all,
            variants_in(&source),
            "ALL, and the variants of the enum in order"
        );
    }
}

/// The variants of `RefusalName` in its source, in order.
fn variants_in(source: &str) -> Vec<&str> {
    let mut lines = source.lines();
    lines
        .find(|l| *l == "pub(crate) enum RefusalName {")
        .expect("the enum");
    lines
        .take_while(|l| *l != "}")
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| l.trim_end_matches(','))
        .collect()
}

#[test]
fn every_name_is_defined_once_in_the_grammar_tools_are_given() {
    let names: Vec<&str> = RefusalName::ALL.iter().map(|n| n.as_str()).collect();
    let unique: HashSet<&str> = names.iter().copied().collect();
    assert_eq!(unique.len(), names.len(), "a name spelled twice: {names:?}");
    for n in &names {
        let mut cs = n.chars();
        assert!(cs.next().is_some_and(|c| c.is_ascii_lowercase()), "{n}");
        assert!(
            cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{n}"
        );
    }
    // A2's rows whose runner is both or gct (1, 5-10, 12, 13, 17-20, 22-24,
    // 32, 34), not-utf8, the sibling's manifest-placing-failed, second-run, and
    // the two lines of the supervisor that had no name and `unmet-scenario`
    // (2026-12-29).
    let expected = [
        "whole-sentence",
        "invisible-character",
        "undeclared-need",
        "unused-need",
        "unexplained-need",
        "undecided-need",
        "duplicate-need",
        "duplicate-feature-name",
        "near-miss-need-tag",
        "early-exit",
        "unplaced-manifest",
        "all-unmet",
        "host-lacks-need",
        "foreign-pending-file",
        "copy-start-failed",
        "copy-stopped",
        "copy-end-unknown",
        "copy-report-failed",
        "unmet-scenario",
        "invalid-need-name",
        "duplicate-test-name",
        "not-utf8",
        "manifest-placing-failed",
        "second-run",
    ];
    assert_eq!(names, expected);
}

// --- The frame -----------------------------------------------------------------

#[test]
fn the_frame_has_its_four_forms() {
    let n = RefusalName::WholeSentence;
    assert_eq!(
        frame_text(
            n,
            &Place::Line {
                file: "tests/steps.rs".into(),
                line: 12
            },
            "msg."
        ),
        "tests/steps.rs:12: error[whole-sentence]: msg."
    );
    assert_eq!(
        frame_text(n, &Place::File("features/a.feature".into()), "msg."),
        "features/a.feature: error[whole-sentence]: msg."
    );
    assert_eq!(
        frame_text(
            n,
            &Place::NotFound {
                subject: "definition"
            },
            "msg."
        ),
        "error[whole-sentence]: msg. The place of this definition could not be found."
    );
    assert_eq!(
        frame_text(n, &Place::Unplaced, "msg."),
        "error[whole-sentence]: msg."
    );
    assert_eq!(PREFIX, "gherkin-cargo-test: ");
}

// --- The place -----------------------------------------------------------------

fn exists_in<'a>(files: &'a [&'a str]) -> impl Fn(&Path) -> bool + 'a {
    move |p: &Path| files.iter().any(|f| Path::new(f) == p)
}

#[cfg(unix)]
#[test]
fn a_package_path_is_kept_relative_to_the_package_folder() {
    let ex = exists_in(&["/w/pkg/tests/steps.rs"]);
    assert_eq!(
        place_file("tests/steps.rs", Path::new("/w/pkg"), &ex).as_deref(),
        Some("tests/steps.rs")
    );
}

#[cfg(unix)]
#[test]
fn a_workspace_member_path_is_made_relative_to_the_member_folder() {
    // rustc is given `member/tests/steps.rs` (relative to the workspace
    // root); the run's working directory is the member's folder.
    let ex = exists_in(&["/ws/member/tests/steps.rs"]);
    assert_eq!(
        place_file("member/tests/steps.rs", Path::new("/ws/member"), &ex).as_deref(),
        Some("tests/steps.rs")
    );
}

#[cfg(unix)]
#[test]
fn an_absolute_path_is_made_relative_to_the_working_directory() {
    let ex = exists_in(&["/opt/cargo/registry/src/dep/src/lib.rs"]);
    assert_eq!(
        place_file(
            "/opt/cargo/registry/src/dep/src/lib.rs",
            Path::new("/opt/pkg"),
            &ex
        )
        .as_deref(),
        Some("../cargo/registry/src/dep/src/lib.rs")
    );
}

/// The file of a dependency that cargo knows by a link: its place is the one
/// it has from the real working directory, not a climb to the root.
#[cfg(unix)]
#[test]
fn an_absolute_path_through_a_link_is_made_relative_too() {
    let top = std::env::temp_dir().join(format!("gct-place-by-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    std::fs::create_dir_all(top.join("real/dep")).unwrap();
    std::fs::create_dir_all(top.join("real/pkg")).unwrap();
    std::fs::write(top.join("real/dep/steps.rs"), "").unwrap();
    std::os::unix::fs::symlink("real", top.join("link")).unwrap();
    let cwd = std::fs::canonicalize(top.join("real/pkg")).unwrap();
    let given = top.join("link/dep/steps.rs");
    assert_eq!(
        place_file(given.to_str().unwrap(), &cwd, &|p: &Path| p.is_file()).as_deref(),
        Some("../dep/steps.rs")
    );
    std::fs::remove_dir_all(&top).unwrap();
}

#[cfg(unix)]
#[test]
fn a_path_found_nowhere_is_no_place() {
    let ex = exists_in(&[]);
    assert_eq!(place_file("tests/steps.rs", Path::new("/w/pkg"), &ex), None);
    assert_eq!(
        place_file("/elsewhere/steps.rs", Path::new("/w/pkg"), &ex),
        None
    );
}

#[cfg(unix)]
#[test]
fn on_unix_a_backslash_is_part_of_a_file_name() {
    // `\` is not a separator on Unix: a file named `a\b.rs` keeps its name.
    let ex = exists_in(&["/w/pkg/tests/a\\b.rs"]);
    assert_eq!(
        place_file("tests/a\\b.rs", Path::new("/w/pkg"), &ex).as_deref(),
        Some("tests/a\\b.rs")
    );
}

#[cfg(windows)]
#[test]
fn on_windows_a_backslash_path_is_printed_with_slashes() {
    let ex = exists_in(&["C:\\ws\\member\\tests\\steps.rs"]);
    assert_eq!(
        place_file("member\\tests\\steps.rs", Path::new("C:\\ws\\member"), &ex).as_deref(),
        Some("tests/steps.rs")
    );
}

// --- Whole-sentence: the scenarios' exact messages ---------------------------

fn msg(p: &str) -> String {
    whole_sentence_message(p).unwrap_or_else(|| panic!("{p:?} must be refused"))
}

#[test]
fn no_caret_at_the_start() {
    assert_eq!(
        msg(r"the counter is (\d+)$"),
        format!(
            r"the pattern the counter is (\d+)$ is not written in the whole-sentence form: it does not start with ^. Write it as ^the counter is (\d+)$. {TAIL}"
        )
    );
}

#[test]
fn no_dollar_at_the_end() {
    assert_eq!(
        msg(r"^the counter is (\d+)"),
        format!(
            r"the pattern ^the counter is (\d+) is not written in the whole-sentence form: it does not end with $. Write it as ^the counter is (\d+)$. {TAIL}"
        )
    );
}

#[test]
fn the_multi_line_flag() {
    assert_eq!(
        msg(r"^(?m)the counter is (\d+)$"),
        format!(
            r"the pattern ^(?m)the counter is (\d+)$ is not written in the whole-sentence form: it has the multi-line flag. Write it as ^the counter is (\d+)$. {TAIL}"
        )
    );
}

#[test]
fn a_bar_outside_every_group() {
    assert_eq!(
        msg(r"^I add (\d+)|I subtract (\d+)$"),
        format!(
            r"the pattern ^I add (\d+)|I subtract (\d+)$ is not written in the whole-sentence form: it has a bar outside every group. Write it as ^(?:I add (\d+)|I subtract (\d+))$. {TAIL}"
        )
    );
}

#[test]
fn a_case_marker_before_the_caret_is_refused_and_moved_after_it() {
    assert_eq!(
        msg(r"(?i)^the counter is (\d+)$"),
        format!(
            r"the pattern (?i)^the counter is (\d+)$ is not written in the whole-sentence form: it does not start with ^. Write it as ^(?i)the counter is (\d+)$. {TAIL}"
        )
    );
}

#[test]
fn every_fault_in_order_joined_as_a_list() {
    assert_eq!(
        msg("a|(?m)b"),
        format!("the pattern a|(?m)b is not written in the whole-sentence form: it does not start with ^, it does not end with $, it has a bar outside every group and it has the multi-line flag. Write it as ^(?:a|b)$. {TAIL}")
    );
    assert_eq!(
        msg("a"),
        format!("the pattern a is not written in the whole-sentence form: it does not start with ^ and it does not end with $. Write it as ^a$. {TAIL}")
    );
}

#[test]
fn a_body_beginning_with_not_a_word_boundary_says_so() {
    assert_eq!(
        msg(r"\Bfoo$"),
        format!(
            r"the pattern \Bfoo$ is not written in the whole-sentence form: it does not start with ^. Write it as ^\Bfoo$. The pattern begins with \B, which looks at the text before it; in the form shown nothing comes before it, so check that the form still matches what you meant. {TAIL}"
        )
    );
}

#[test]
fn a_body_beginning_with_not_a_word_boundary_says_so_when_wrapped_for_a_bar() {
    // gnt tests the body before the wrap for a bar (first review, F1).
    assert_eq!(
        msg(r"^\Ba|b$"),
        format!(
            r"the pattern ^\Ba|b$ is not written in the whole-sentence form: it has a bar outside every group. Write it as ^(?:\Ba|b)$. The pattern begins with \B, which looks at the text before it; in the form shown nothing comes before it, so check that the form still matches what you meant. {TAIL}"
        )
    );
}

#[test]
fn a_bracket_in_a_capture_name_opens_no_class() {
    // First review, F2: the characters of a capture name are not pattern text.
    for p in [r"^(?P<a[>x)|b]$", r"^(?<a[>x)|b]$"] {
        assert!(
            msg(p).contains("it has a bar outside every group"),
            "{p:?}: {}",
            msg(p)
        );
    }
    for p in [
        r"^(?<a[>x)b$",
        r"^(?P<a[>x)b$",
        r"^(?P<a]>x)b$",
        "^(?x)(?P<a[>x) b$",
    ] {
        assert_eq!(whole_sentence_message(p), None, "{p:?}");
    }
    let m = msg(r"^(?P<a[>x)|b$");
    assert!(
        m.contains("it has a bar outside every group") && !m.contains("does not end with $"),
        "{m}"
    );
}

#[test]
fn an_escaped_bracket_closes_nothing_and_leaves_the_class_state_clean() {
    // First review, F5 (M26): the escape arm resets the class-start state.
    assert_eq!(whole_sentence_message(r"^[\]]$"), None);
    assert!(msg(r"^[\]]|b$").contains("it has a bar outside every group"));
}

#[test]
fn a_flag_group_that_turns_free_spacing_off_is_followed() {
    // First review, F5 (M9): after (?-x) a space and a # are literal again.
    let m = msg("^(?x)(?-x)a #|b$");
    assert!(
        m.contains("it has a bar outside every group") && !m.contains("does not end with $"),
        "{m}"
    );
}

// --- Whole-sentence: what is accepted ------------------------------------------

#[test]
fn the_whole_sentence_form_is_accepted() {
    for p in [
        r"^the counter is (\d+)$",
        r"^I (add|subtract) (\d+)$",
        r"^(?i)the counter is (\d+)$",
        r"^(?-m)a$",
        r"^(?i:a|b)$",
        r"^a[|]b$",
        r"^a\|b$",
        r"^[]|]$",
        r"^[^]|]$",
        r"^[-|]$",
        r"^[a[b|c]]$",
        r"^[[:alpha:]|]$",
        r"^a\$$",
        r"^\p{Greek}+$",
        r"^\x{7C}$",
        r"^(?P<n>a|b)$",
        r"^(?<n>a|b)$",
        r"^(?x) a # a comment | with a bar and a ( paren
             b$",
        r"^(?x)( ?i)a$",
        "^$",
        "^the cost is \\$5 (net)$",
        r"^(?s).$",
        r"^(?R)a$",
        r"^(?U)a+$",
    ] {
        assert_eq!(whole_sentence_message(p), None, "{p:?} must be accepted");
    }
}

#[test]
fn what_define_exact_builds_is_in_the_form() {
    for text in ["costs $5 (net)", "a | b", "a # b", "(?m)", "x$", "^y"] {
        let built = format!("^{}$", regex::escape(text));
        assert_eq!(whole_sentence_message(&built), None, "{built:?}");
    }
}

// --- Whole-sentence: what is refused, and the form shown ------------------------

#[test]
fn faults_and_forms_of_the_rust_grammar() {
    // (pattern, faults, form shown)
    let cases: &[(&str, &str, &str)] = &[
        // The multi-line flag in every spelling that turns it on.
        (r"^(?m:a)$", "it has the multi-line flag", r"^(?:a)$"),
        (r"^(?im:a)$", "it has the multi-line flag", r"^(?i:a)$"),
        (r"^(?im)a$", "it has the multi-line flag", r"^(?i)a$"),
        (r"^(?m-i)a$", "it has the multi-line flag", r"^(?-i)a$"),
        (r"^a(b(?m)c)$", "it has the multi-line flag", r"^a(bc)$"),
        (
            r"(?m)^a$",
            "it does not start with ^ and it has the multi-line flag",
            r"^a$",
        ),
        (
            r"(?im)^a$",
            "it does not start with ^ and it has the multi-line flag",
            r"^(?i)a$",
        ),
        // A bar at depth zero, after a group closed.
        (
            r"^(a)|b$",
            "it has a bar outside every group",
            r"^(?:(a)|b)$",
        ),
        (
            r"^a$|^b$",
            "it has a bar outside every group",
            r"^(?:a$|^b)$",
        ),
        // A bar after a class with a leading `]` closed, and after a nested class.
        (
            r"^[]a]|b$",
            "it has a bar outside every group",
            r"^(?:[]a]|b)$",
        ),
        (
            r"^[a[b]]|c$",
            "it has a bar outside every group",
            r"^(?:[a[b]]|c)$",
        ),
        // An escaped `$` at the end is no anchor; a `$` inside a group neither.
        (r"^a\$", "it does not end with $", r"^a\$$"),
        (r"^(a$)", "it does not end with $", r"^(a$)$"),
        // `\A` and `\z` are not the form's anchors.
        (
            r"\Aa\z",
            "it does not start with ^ and it does not end with $",
            r"^\Aa\z$",
        ),
        // Free-spacing: a bar outside a comment counts; a pattern ending in
        // whitespace or a comment does not end with `$`.
        (
            r"^(?x) a | b $",
            "it has a bar outside every group",
            r"^(?:(?x) a | b )$",
        ),
        ("^(?x)a$ ", "it does not end with $", "^(?x)a$ $"),
        (
            "^(?x)a # note",
            "it does not end with $",
            "^(?x)a # note\n$",
        ),
        // Two standalone markers before the `^` both move after it.
        (r"(?i)(?s)^a$", "it does not start with ^", r"^(?i)(?s)a$"),
        // Free-spacing lets space stand between `(` and `?`.
        (r"^(?x)( ?m)a$", "it has the multi-line flag", r"^(?x)a$"),
    ];
    for (p, faults, form) in cases {
        let m = msg(p);
        let want = format!(
            "the pattern {p} is not written in the whole-sentence form: {faults}. Write it as {form}."
        );
        assert!(m.starts_with(&want), "{p:?}\n got: {m}\nwant: {want}");
        assert!(m.ends_with(TAIL), "{m}");
    }
}

#[test]
fn every_form_shown_compiles_and_is_accepted() {
    for p in [
        r"the counter is (\d+)$",
        r"^the counter is (\d+)",
        r"^(?m)the counter is (\d+)$",
        r"^I add (\d+)|I subtract (\d+)$",
        r"(?i)^the counter is (\d+)$",
        r"a|(?m)b",
        r"^(?m:a)$",
        r"^(?im)a$",
        r"^(?m-i)a$",
        r"(?im)^a$",
        r"^a$|^b$",
        r"^[]a]|b$",
        r"^(?x) a | b $",
        "^(?x)a # note",
        r"\Bfoo$",
        r"(?i)(?s)^a$",
    ] {
        let (form, _) = whole_sentence_form(p);
        regex::Regex::new(&form).unwrap_or_else(|e| panic!("{p:?} -> {form:?}: {e}"));
        assert_eq!(whole_sentence_message(&form), None, "{p:?} -> {form:?}");
    }
}

#[test]
fn the_reading_is_linear_on_a_long_pattern() {
    // A megabyte of nesting, classes and flag groups: a quadratic step would
    // take minutes here; the linear scan takes milliseconds.
    let unit = r"(?m:a)[b[c]](d|e)\(";
    let long = format!("x{}", unit.repeat(1 << 16));
    let started = std::time::Instant::now();
    let m = whole_sentence_message(&long).expect("refused");
    assert!(m.contains("it has the multi-line flag"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

// --- Second read: the survivors and the `\B` after a leading flag group ------

#[test]
fn a_scoped_free_spacing_group_is_followed() {
    // `(?x:...)` turns free spacing on inside the group only; `(?-x:...)` off.
    assert_eq!(whole_sentence_message("^(?x:a # )\n |b)$"), None);
    let m = msg("^(?x)(?-x:a #)|b$");
    assert!(
        m.contains("it has a bar outside every group") && !m.contains("does not end with $"),
        "{m}"
    );
}

#[test]
fn free_spacing_may_stand_between_the_bracket_and_the_question_mark_of_a_named_group() {
    // regex-syntax skips free-spacing whitespace right after `(`; the name's
    // `[` must still open no class.
    let m = msg("^(?x)( ?P<a[>x)|b]$");
    assert!(m.contains("it has a bar outside every group"), "{m}");
}

#[test]
fn every_whitespace_character_of_free_spacing_is_skipped_not_only_the_space() {
    assert!(msg("^(?x)(\t?m)a$").contains("it has the multi-line flag"));
    assert!(msg("^(?x)[\t]]|b$").contains("it has a bar outside every group"));
}

#[test]
fn a_body_beginning_with_not_a_word_boundary_after_a_flag_group_says_so() {
    // gnt carries the case flag outside the source, so its body begins with
    // `\B` for the same author's intent (second read, F4.1).
    for p in [r"(?i)\Bfoo$", r"(?i)^\Bfoo$", r"^(?i)\Bfoo", r"(?i)^\Ba|b$"] {
        let m = msg(p);
        assert!(m.contains(r"The pattern begins with \B"), "{p:?}: {m}");
    }
    // A flag group that is followed by something else says nothing of it.
    assert!(!msg(r"(?i)foo").contains(r"begins with \B"));
}

/// No line of the runner unwinds: `eprintln!` panics when the write fails, the
/// panic can leave `run()`, and a `main` that catches it then ends green. Every
/// line goes through `say_line`. The macro stands only on the lines listed
/// here, each left on purpose. `src/bin/` is another program; a `tests.rs` is
/// no part of a run.
#[test]
fn no_line_of_the_runner_unwinds() {
    const LEFT: [(&str, &str); 2] = [
        // In a unit test of `lib.rs`.
        ("lib.rs", "std::io::stderr(),"),
        // `say_line`, which drops the error.
        (
            "refusal.rs",
            r#"let _ = writeln!(std::io::stderr(), "{line}");"#,
        ),
    ];
    fn walk(dir: &std::path::Path, from: &str, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("list the sources") {
            let path = entry.expect("an entry").path();
            let name = format!("{from}{}", path.file_name().unwrap().to_string_lossy());
            if path.is_dir() {
                if name != "bin" {
                    walk(&path, &format!("{name}/"), found);
                }
            } else if name.ends_with(".rs") && path.file_name() != Some("tests.rs".as_ref()) {
                let source = std::fs::read_to_string(&path).expect("read a source");
                for line in source.lines().map(str::trim) {
                    // `print!` is in `eprint!` too, and `println!` in
                    // `eprintln!`: every printing macro and every handle of
                    // the standard error.
                    let printed = ["print!", "println!", "dbg!", "io::stderr", "io::stdout"]
                        .iter()
                        .any(|way| line.contains(way));
                    if printed && !line.starts_with("//") {
                        found.push((name.clone(), line.to_string()));
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    walk(&sources, "", &mut found);
    let mut left = LEFT.map(|(file, line)| (file.to_string(), line.to_string()));
    // A folder is listed in no fixed order.
    found.sort();
    left.sort();
    assert_eq!(found, left);
}

/// The two unsupervised functions stay hidden from the docs (ruled by the owner
/// on 2026-12-29). No run shows it, so their source is read.
#[test]
fn the_two_unsupervised_functions_stay_hidden() {
    let lines: Vec<&str> = include_str!("../seam.rs").lines().map(str::trim).collect();
    for function in ["__unsupervised_build_trials", "__unsupervised_run_with"] {
        let head = format!("pub fn {function}(");
        let at = lines.iter().position(|l| l.starts_with(&head));
        let at = at.unwrap_or_else(|| panic!("no {function}"));
        // What stands on it: its attributes and its doc.
        let hidden = lines[..at]
            .iter()
            .rev()
            .take_while(|l| l.starts_with("#[") || l.starts_with("//"))
            .any(|l| *l == "#[doc(hidden)]");
        assert!(hidden, "{function} has no #[doc(hidden)]");
    }
}
