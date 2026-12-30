// Executed proof of host needs (0.13.0; D35 to D51, D56, D76, D77, D112, D119,
// D133, D139 to D146, D165). Each case makes a project in a folder of its own
// under the system's temporary folder, runs this binary again there as a
// project's test target, and reads the exit code, what the run printed, which
// checks were asked, which steps ran and the manifest it left.
//
// harness = false: the cases are libtest-mimic trials, so a name given as
// argument runs the cases that hold it.

#[path = "evidence/evidence.rs"]
mod evidence;
#[path = "needs/needs.rs"]
mod needs;
#[path = "supervised/project.rs"]
mod project;
#[path = "needs/suite.rs"]
mod suite;

use libtest_mimic::{Arguments, Trial};
use project::{Ran, OLDER};
use suite::{outcome, times, Suite, LINE_14, LINE_8, SANDBOX};

const CONFINED: &str = "a sandboxed run is confined";
const SAVED: &str = "the counter is saved";
const UNMET: &str = "features/sandbox.feature:4: unmet: \"Sandboxed runs :: a sandboxed run is confined\" was not run on this host. It needs sandbox: These scenarios start a sandbox, and this host cannot make one.";
/// The failing test of the same scenario, where a flag starts it.
const UNMET_RED: &str = "features/sandbox.feature:4: error[unmet-scenario]: \"Sandboxed runs :: a sandboxed run is confined\" was not run: it needs what this host lacks, and --ignored and --include-ignored do not change that. It needs sandbox: These scenarios start a sandbox, and this host cannot make one. Run it on a host that has it, or leave the flag out.";

/// One scenario that needs the sandbox (tag on line 3) and one that needs
/// nothing.
fn two(answer: &str) -> Suite {
    without_need().need("sandbox", SANDBOX, answer)
}

fn without_need() -> Suite {
    Suite::new().manifest().feature(
        "sandbox",
        "Sandboxed runs",
        "",
        &[
            (CONFINED, "@needs:sandbox", "the write is refused"),
            (SAVED, "", "the counter is 1"),
        ],
    )
}

fn row(title: &str, status: &str) -> String {
    format!("{{\"file\":\"sandbox.feature\",\"title\":\"{title}\",\"status\":\"{status}\"}}\n")
}

fn account(rows: &[(&str, &str)]) -> String {
    let rows: String = rows.iter().map(|(t, s)| row(t, s)).collect();
    format!("{{\"run-manifest\":1}}\n{rows}")
}

/// Every selection a run can be given, and cargo-nextest's one process for
/// each trial (its variable and an exact name), over the project of `two`.
const SELECTIONS: &[(&str, &[&str])] = &[
    ("everything", &[]),
    ("a filter on the tagged scenario", &["confined"]),
    ("a filter on the other scenario", &["is saved"]),
    ("a filter on nothing", &["no such name"]),
    ("a skip", &["--skip", "confined"]),
    (
        "an exact name",
        &["--exact", "Sandboxed runs :: the counter is saved"],
    ),
    ("a listing", &["--list"]),
    ("ignored", &["--ignored"]),
    ("ignored too", &["--include-ignored"]),
];

fn nextest(s: &Suite, args: &[&str]) -> Ran {
    let mut cmd = s.command(args);
    cmd.env("NEXTEST", "1");
    Ran::of(cmd.output().expect("start a run"))
}

/// A refusal on record: red under every selection, said once, older manifest
/// kept. `runs` says whether the scenario with no need still runs.
fn red_everywhere(s: &Suite, refusal: &str, runs: bool) {
    for (what, args) in SELECTIONS {
        let ran = s.run(args);
        let all = format!("{what}:\n{}\n{}", ran.stdout, ran.stderr);
        assert_eq!(ran.code, Some(101), "{all}");
        assert_eq!(times(&ran, refusal), 1, "{all}");
        assert_eq!(s.manifest_text(), OLDER, "{all}");
        assert!(!s.ran().contains(&"^the write is refused$".into()), "{all}");
        assert_eq!(times(&ran, "unmet"), 0, "{all}");
        if !runs {
            assert_eq!(s.ran(), [""; 0], "{all}");
        }
    }
    let ran = nextest(s, &["--exact", "Sandboxed runs :: the counter is saved"]);
    assert_eq!(ran.code, Some(101));
    assert_eq!(times(&ran, refusal), 1, "{}{}", ran.stdout, ran.stderr);
}

// --- An unmet scenario ------------------------------------------------------------

fn an_unmet_scenario_is_not_run_and_the_run_says_why() {
    let s = two("no");
    let ran = s.run(&[]);
    ran.is(0, &[UNMET]);
    assert_eq!(
        outcome(&ran, "Sandboxed runs :: a sandboxed run is confined"),
        ["unmet ignored"]
    );
    assert_eq!(
        outcome(&ran, "Sandboxed runs :: the counter is saved"),
        ["ok"]
    );
    assert_eq!(s.ran(), ["^the counter is 1$"]);
    // Asked once, by the copy alone.
    assert_eq!(s.asked(), ["sandbox"]);
    assert_eq!(
        s.manifest_text(),
        account(&[(CONFINED, "unmet"), (SAVED, "passed")])
    );
}

fn a_host_that_has_the_need_runs_the_scenario() {
    let s = two("yes");
    let ran = s.run(&[]);
    ran.is(0, &[]);
    assert_eq!(s.ran(), ["^the counter is 1$", "^the write is refused$"]);
    assert_eq!(times(&ran, "unmet"), 0);
    assert_eq!(
        s.manifest_text(),
        account(&[(CONFINED, "passed"), (SAVED, "passed")])
    );
}

fn every_lacking_need_is_named_once_in_the_order_of_the_tags() {
    let s = Suite::new()
        .need("administrator", "Only an administrator may do this", "no")
        .need("sandbox", SANDBOX, "yes")
        .need("windows", "This is how Windows does it!", "no")
        .feature(
            "sandbox",
            "Say \"hi\"",
            "@needs:windows",
            &[
                (
                    CONFINED,
                    "@needs:sandbox @needs:administrator @needs:windows",
                    "the write is refused",
                ),
                (SAVED, "@needs:sandbox", "the counter is 1"),
            ],
        )
        .feature("tally", "Tally", "", &[("adds up", "", "it adds up")]);
    let windows = "It needs windows: This is how Windows does it!";
    s.run(&[]).is(
        0,
        &[
            &format!("features/sandbox.feature:5: unmet: \"Say \\\"hi\\\" :: a sandboxed run is confined\" was not run on this host. {windows} It needs administrator: Only an administrator may do this."),
            &format!("features/sandbox.feature:9: unmet: \"Say \\\"hi\\\" :: the counter is saved\" was not run on this host. {windows}"),
        ],
    );
    assert_eq!(s.asked(), ["administrator", "sandbox", "windows"]);
    // Started all the same, the failing test names every lacking need as the
    // line does.
    let ran = s.run(&["--include-ignored"]);
    let red = format!("features/sandbox.feature:5: error[unmet-scenario]: \"Say \\\"hi\\\" :: a sandboxed run is confined\" was not run: it needs what this host lacks, and --ignored and --include-ignored do not change that. {windows} It needs administrator: Only an administrator may do this. Run it on a host that has it, or leave the flag out.");
    assert_eq!(ran.code, Some(101));
    assert_eq!(
        ran.stdout.lines().filter(|l| *l == red).count(),
        1,
        "{}",
        ran.stdout
    );
}

fn an_outlines_tag_reaches_every_row() {
    let mut s = Suite::new().manifest().need("sandbox", SANDBOX, "no");
    s.file(
        "sandbox",
        "Feature: Sandboxed runs\n\n  @needs:sandbox\n  Scenario Outline: run <n>\n    Then it runs\n\n    Examples:\n      | n |\n      | 1 |\n      | 2 |\n      | 3 |\n\n  Scenario: plain\n    Then it runs\n",
    );
    s.add(&["bind", "sandbox", "^it runs$", "pass"]);
    let ran = s.run(&[]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.stdout, ran.stderr);
    let lines: Vec<String> = (1..4)
        .map(|n| format!("features/sandbox.feature:4: unmet: \"Sandboxed runs :: run {n} [{n}]\" was not run on this host. It needs sandbox: {SANDBOX}"))
        .collect();
    assert_eq!(ran.said(), lines);
    assert_eq!(
        s.manifest_text(),
        account(&[
            ("plain", "passed"),
            ("run 1 [1]", "unmet"),
            ("run 2 [2]", "unmet"),
            ("run 3 [3]", "unmet")
        ])
    );
}

/// The unmet line under each selection: said for the scenarios the selection
/// reached, never by a listing, and never beside the failure of its own body.
fn an_unmet_scenario_under_each_selection() {
    let s = two("no");
    for (what, args, code, said) in [
        ("other", &["is saved"][..], 0, &[][..]),
        ("skip", &["--skip", "confined"], 0, &[]),
        ("check", &["definitions"], 101, &["the filter \"definitions\" ran no scenario in features; if it names a scenario of another test target, pick that target: cargo test --test <target> -- \"definitions\""]),
        ("both", &["Sandboxed"], 0, &[UNMET]),
        ("list", &["--list"], 0, &[]),
    ] {
        let ran = s.run(args);
        assert_eq!((ran.code, ran.said()), (Some(code), said.to_vec()), "{what}");
        // None is a full run, so none places a manifest, also where every
        // scenario this host can run ran.
        assert_eq!(s.manifest_text(), OLDER, "{what}");
    }
    let listed = s.run(&["--list"]).stdout;
    assert!(
        listed.contains("[unmet] Sandboxed runs :: a sandboxed run is confined: test"),
        "{listed}"
    );
    assert_eq!(s.asked(), ["sandbox"], "a listing shows the label");
    // The body never runs the steps: it fails under its own name.
    // The full run of the two is red with no `failed` row, and says that its
    // manifest is withheld.
    let withheld = "the manifest features/run-manifest.ndjson was withheld: the run is red and no row of it reads failed. A manifest already in that place is not this run's.";
    for (args, said) in [
        (["--ignored"], &[][..]),
        (["--include-ignored"], &[withheld]),
    ] {
        let ran = s.run(&args);
        ran.is(101, said);
        assert_eq!(s.manifest_text(), OLDER, "{args:?}");
        assert_eq!(times(&ran, UNMET_RED), 1, "{}{}", ran.stdout, ran.stderr);
        assert!(!s.ran().contains(&"^the write is refused$".into()));
    }
    let name = "Sandboxed runs :: a sandboxed run is confined";
    let ran = nextest(&s, &["--exact", name, "--ignored"]);
    assert_eq!((ran.code, times(&ran, UNMET_RED)), (Some(101), 1));
    let ran = nextest(&s, &["--exact", "Sandboxed runs :: the counter is saved"]);
    assert_eq!((ran.code, times(&ran, "unmet")), (Some(0), 0));
    assert_eq!(s.asked(), ["sandbox"], "asked in every process");
}

/// D38, D51: the binding checks come first, the other tags after.
fn what_outranks_an_unmet_scenario_and_what_it_outranks() {
    let scenarios = [
        ("skipped", "@needs:sandbox @skip", "it runs"),
        ("todo", "@todo @needs:sandbox", "it runs"),
        ("plain", "", "it runs"),
    ];
    let mut s = Suite::new()
        .manifest()
        .need("sandbox", SANDBOX, "no")
        .feature("sandbox", "Sandboxed runs", "", &scenarios);
    let ran = s.run(&[]);
    assert_eq!((ran.code, ran.said().len()), (Some(0), 2), "{}", ran.stderr);
    assert_eq!(
        s.manifest_text(),
        account(&[("plain", "passed"), ("skipped", "unmet"), ("todo", "unmet")])
    );
    // Two definitions for its sentence: a binding fault, on every host.
    s.add(&["bind", "sandbox", "^it (runs)$", "pass"]);
    let ran = s.run(&["skipped"]);
    assert_eq!(ran.code, Some(101));
    assert!(
        times(&ran, "unmet") == 0 && times(&ran, "^it (runs)$") > 0,
        "{}",
        ran.stdout
    );
    // No step code at all.
    let mut s = two("no");
    s.file(
        "sandbox",
        "Feature: Sandboxed runs\n\n  @needs:sandbox\n  Scenario: a sandboxed run is confined\n    Then the write is refused\n    And nobody bound this\n\n  Scenario: the counter is saved\n    Then the counter is 1\n",
    );
    let ran = s.run(&[]);
    assert_eq!((ran.code, times(&ran, "unmet")), (Some(101), 0));
    assert!(times(&ran, "// nobody bound this") == 1, "{}", ran.stdout);
}

// --- The reds about a need ----------------------------------------------------------

fn an_undeclared_need_is_red_in_every_run() {
    let refusal = "features/sandbox.feature:3: error[undeclared-need]: the tag @needs:sandbox names the need \"sandbox\", which the needs of \"features\" do not declare. Declare it there once, with a sentence and a check, or pass the existing declaration to \"features\", or remove the tag.";
    let s = without_need();
    red_everywhere(&s, refusal, true);
    let ran = s.run(&[]);
    // The scenario that carries the tag fails, the other runs, one check says
    // the refusal.
    let failed = ["FAILED"];
    assert_eq!(
        outcome(&ran, "Sandboxed runs :: a sandboxed run is confined"),
        failed
    );
    assert_eq!(outcome(&ran, "refused: undeclared-need"), failed);
    assert_eq!(
        outcome(&ran, "Sandboxed runs :: the counter is saved"),
        ["ok"]
    );
    assert_eq!(s.ran(), ["^the counter is 1$"]);
    // The failing test of the scenario carries the refusal's name, at the
    // scenario's place.
    let why = "features/sandbox.feature:4: error[undeclared-need]: this scenario was not run: its tag @needs:sandbox names a need that the needs of \"features\" do not declare. Declare it, or remove the tag.";
    assert_eq!(
        ran.stdout.lines().filter(|l| *l == why).count(),
        1,
        "{}",
        ran.stdout
    );
    // Another need declared does not stand for it, and the first of two tags
    // in the order of the files is the one refused.
    let s = Suite::new()
        .need("other", "Something else entirely.", "yes")
        .feature("b", "B", "", &[("b", "@needs:zebra", "it runs")])
        .feature(
            "a",
            "A",
            "@needs:other @needs:apple",
            &[("a", "", "it runs")],
        );
    let ran = s.run(&[]);
    assert_eq!(ran.code, Some(101));
    assert_eq!(
        times(
            &ran,
            "features/a.feature:1: error[undeclared-need]: the tag @needs:apple"
        ),
        1
    );
    // One refusal; the two other lines of the name are the scenarios' own.
    assert_eq!(times(&ran, "error[undeclared-need]: the tag "), 1);
    assert_eq!(times(&ran, "error[undeclared-need]: this scenario "), 2);
    // A scenario with two such tags: its own failing test names the tag that
    // the refusal names, the first.
    let ran = Suite::new()
        .feature(
            "a",
            "A",
            "",
            &[("a", "@needs:apple @needs:zebra", "it runs")],
        )
        .run(&[]);
    assert_eq!(times(&ran, "the tag @needs:apple "), 1);
    assert_eq!(times(&ran, "its tag @needs:apple names"), 1);
    assert_eq!(times(&ran, "@needs:zebra"), 0);
}

fn an_unused_need_is_red_in_a_full_run_only() {
    let refusal = format!("{LINE_8}: error[unused-need]: the needs of \"features\" declare \"administrator\", and no scenario in \"features\" carries @needs:administrator. Remove it from the needs of \"features\", or tag the scenarios there that need it.");
    let s = two("yes").need("administrator", "Only an administrator may.", "panic asked");
    for args in [&[][..], &["--include-ignored"]] {
        let ran = s.run(args);
        assert_eq!(
            (ran.code, times(&ran, &refusal)),
            (Some(101), 1),
            "{}{}",
            ran.stdout,
            ran.stderr
        );
        assert_eq!(s.ran().len(), 2, "the scenarios run");
        assert_eq!(s.manifest_text(), OLDER);
        assert_eq!(s.asked(), ["sandbox"], "no rule needs the other answer");
    }
    for (what, args) in &SELECTIONS[1..8] {
        let ran = s.run(args);
        assert_eq!(
            times(&ran, "administrator"),
            0,
            "{what}: {}{}",
            ran.stdout,
            ran.stderr
        );
        let red = *what == "a filter on nothing";
        assert_eq!(ran.code, Some(if red { 101 } else { 0 }), "{what}");
    }
    let ran = nextest(&s, &["--exact", "Sandboxed runs :: the counter is saved"]);
    assert_eq!((ran.code, times(&ran, "administrator")), (Some(0), 0));
}

/// The tag may stand in the file that could not be read, or be the one refused.
fn an_unused_need_is_not_claimed_beside_a_file_nobody_could_read() {
    for bad in [
        "no feature here\n",
        "@needs-administrator\nFeature: B\n  Scenario: s\n    Then it runs\n",
    ] {
        let mut s = two("yes").need("administrator", "Only an administrator may.", "yes");
        s.file("bad", bad);
        let ran = s.run(&[]);
        assert_eq!(
            (ran.code, times(&ran, "unused-need")),
            (Some(101), 0),
            "{}",
            ran.stdout
        );
    }
}

fn a_check_that_gives_no_answer_is_red_and_nothing_runs() {
    let tail = "A need is never taken as present or lacking on a guess. Make the check answer true or false, at once and without waiting.";
    let s = two("panic no such\\ntool");
    red_everywhere(&s, &format!("{LINE_8}: error[undecided-need]: the check of the need \"sandbox\" raised an error: no such\\ntool. {tail}"), false);
    let ran = s.run(&[]);
    assert_eq!(outcome(&ran, "refused: undecided-need"), ["FAILED"]);
    assert!(ran.stdout.contains("running 1 test\n"), "{}", ran.stdout);
}

/// A check that ends the process has not answered either.
fn a_check_that_ends_the_process_is_red() {
    let s = two("exit 0");
    let ran = s.run(&[]);
    assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
    assert_eq!((s.ran().len(), s.manifest_text()), (0, OLDER.to_string()));
    assert_eq!(times(&ran, "error[copy-stopped]"), 1, "{}", ran.stderr);
}

fn a_need_declared_twice_is_refused_naming_both_places() {
    let said = |at: &str, first: &str| {
        format!("{at}: error[duplicate-need]: the need \"sandbox\" is declared a second time; the first declaration is at {first}. A need has one declaration: keep one.")
    };
    // In one directory: from another place, and from the same one (a loop).
    for (word, at) in [("again", LINE_14), ("need", LINE_8)] {
        let s = two("no").say(&[word, "sandbox", SANDBOX, "no"]);
        red_everywhere(&s, &said(at, LINE_8), false);
        assert_eq!(s.asked(), [""; 0], "refused before a check is asked");
    }
    // In two directories of one process: one place and one sentence is one
    // declaration, anything else is two.
    let s = two("no").say(&["twice"]);
    s.run(&[]).is(0, &[UNMET]);
    for (word, at) in [("other-place", LINE_14), ("other-words", LINE_8)] {
        let s = two("no").say(&["twice"]).say(&[word]);
        let ran = s.run(&[]);
        assert_eq!(
            (ran.code, times(&ran, &said(at, LINE_8))),
            (Some(101), 1),
            "{}",
            ran.stderr
        );
    }
}

fn a_declaration_nobody_can_use_is_refused() {
    let fix = "Use lowercase letters, digits and hyphens, beginning with a letter, such as \"sandbox-tool\".";
    for name in [
        "",
        "Sandbox",
        "sand box",
        "1st",
        "-a",
        "a_b",
        "caf\u{e9}",
        "needs:a",
    ] {
        let s = two("yes").need(name, "Two words.", "yes");
        let ran = s.run(&[]);
        let said = format!("{LINE_8}: error[invalid-need-name]: the need name \"{name}\" cannot be written in a need tag. {fix}");
        assert_eq!(
            (ran.code, times(&ran, &said)),
            (Some(101), 1),
            "{name}: {}",
            ran.stderr
        );
    }
    let such = "Explain it in a sentence, such as \"These scenarios start a sandbox, and this host cannot make one.\"";
    for (why, fault) in [
        ("", "has no explanation"),
        (" \u{a0}\u{2003} ", "has no explanation"),
        (" sandbox  ", "is explained in one word (\"sandbox\")"),
    ] {
        let s = without_need().need("sandbox", why, "no");
        let refusal =
            format!("{LINE_8}: error[unexplained-need]: the need \"sandbox\" {fault}. {such}");
        red_everywhere(&s, &refusal, false);
        assert_eq!(s.asked(), [""; 0]);
    }
}

/// `catch_unwind` around the declarations does not turn the run green.
fn a_refused_declaration_that_the_project_catches_is_red() {
    let s = two("yes").need("sandbox", SANDBOX, "yes").say(&["caught"]);
    let ran = s.run(&[]);
    // The panic hook's print where it was raised, and the runner's line at the
    // end, for the code caught it and no trial ran.
    assert_eq!(
        (
            ran.code,
            times(&ran, "error[duplicate-need]"),
            times(&ran, "gherkin-cargo-test: tests/needs/needs.rs:")
        ),
        (Some(101), 2, 1),
        "{}",
        ran.stderr
    );
    assert_eq!((ran.stdout.as_str(), s.ran().len()), ("", 0));
}

fn a_declaration_whose_place_is_not_found_says_so() {
    let s = two("yes").need("windows", "one", "yes");
    std::fs::remove_file(s.project.dir.join("tests/needs/needs.rs")).expect("removed");
    let ran = s.run(&[]);
    let line = ran.stderr.lines().find(|l| l.contains("error["));
    assert_eq!(line, Some("error[unexplained-need]: the need \"windows\" is explained in one word (\"one\"). Explain it in a sentence, such as \"These scenarios start a sandbox, and this host cannot make one.\" The place of this declaration could not be found."));
}

fn a_host_said_to_have_everything() {
    let s = two("yes").say(&["every"]);
    s.run(&[]).is(0, &[]);
    assert_eq!(s.ran().len(), 2);
    let refusal = format!("{LINE_8}: error[host-lacks-need]: this host is declared to have every need, and the check of the need \"sandbox\" answered no. Give the host what it lacks, or stop declaring that it has every need.");
    red_everywhere(&two("no").say(&["every"]), &refusal, false);
    // Every declared need is asked, one that no tag names too, and the first
    // in the order of declaration is the one named.
    let s = two("yes")
        .need("administrator", "Only an administrator may.", "no")
        .need("windows", "Only Windows does this.", "no")
        .say(&["every"]);
    let ran = s.run(&["is saved"]);
    assert_eq!(s.asked(), ["sandbox", "administrator", "windows"]);
    assert_eq!(
        (
            ran.code,
            times(&ran, "the need \"administrator\" answered no")
        ),
        (Some(101), 1)
    );
    assert_eq!(times(&ran, "error["), 1);
    // With nothing declared it says nothing (D112).
    let s = Suite::new()
        .say(&["every"])
        .feature("a", "A", "", &[("a", "", "it runs")]);
    s.run(&[]).is(0, &[]);
}

// --- A run in which nothing ran -------------------------------------------------------

fn all_unmet(under: &str, count: usize, rest: &str) -> String {
    format!("error[all-unmet]: no scenario ran in \"features\"{under}: {count} scenario(s) need what this host lacks (sandbox){rest}. A run in which nothing ran is never green. Run it on a host that has sandbox, or choose other scenarios.")
}

fn a_run_in_which_this_host_runs_no_scenario_is_red() {
    let of = |other: (&str, &str, &str)| {
        Suite::new()
            .manifest()
            .need("sandbox", SANDBOX, "no")
            .feature(
                "sandbox",
                "Sandboxed runs",
                "",
                &[(CONFINED, "@needs:sandbox", "it runs"), other],
            )
    };
    let every = of(("another", "@needs:sandbox", "it runs"));
    let parked = of(("another", "@skip", "it runs"));
    for (s, count, rest) in [(&every, 2, ""), (&parked, 1, " and the rest are skipped")] {
        let ran = s.run(&[]);
        assert_eq!(ran.code, Some(101), "{}", ran.stdout);
        assert_eq!(
            times(&ran, &all_unmet("", count, rest)),
            1,
            "{}",
            ran.stdout
        );
        assert_eq!(
            ran.said().len(),
            count,
            "each scenario is named: {}",
            ran.stderr
        );
        assert_eq!(outcome(&ran, "refused: all-unmet"), ["FAILED"]);
        assert_eq!(s.manifest_text(), OLDER);
        assert!(!s.project.dir.join(project::PENDING).exists());
    }
    // A listing runs nothing and claims nothing, and writes no manifest
    // although every row is known.
    every.run(&["--list"]).is(0, &[]);
    assert_eq!(every.manifest_text(), OLDER);
    let ran = nextest(&every, &["--exact", "refused: all-unmet"]);
    assert_eq!((ran.code, times(&ran, "error[all-unmet]")), (Some(101), 1));
    for args in [&["--ignored"][..], &["--include-ignored"]] {
        let ran = every.run(args);
        assert_eq!(
            (ran.code, times(&ran, "all-unmet")),
            (Some(101), 0),
            "{}",
            ran.stdout
        );
        // The text of each failing test, not the line of a green run.
        for (line, name) in [(4, CONFINED), (8, "another")] {
            let red = format!("features/sandbox.feature:{line}: error[unmet-scenario]: \"Sandboxed runs :: {name}\" was not run: it needs what this host lacks, and --ignored and --include-ignored do not change that. It needs sandbox: {SANDBOX} Run it on a host that has it, or leave the flag out.");
            assert_eq!(
                ran.stdout.lines().filter(|l| *l == red).count(),
                1,
                "{}",
                ran.stdout
            );
        }
        assert_eq!(times(&ran, "was not run on this host"), 0);
        assert_eq!(every.manifest_text(), OLDER);
    }
    // A scenario held in the debt register beside it runs nothing either.
    let mut held = Suite::new()
        .need("sandbox", SANDBOX, "no")
        .say(&["wip", "held"])
        .feature(
            "sandbox",
            "Sandboxed runs",
            "",
            &[(CONFINED, "@needs:sandbox", "it runs")],
        );
    held.file(
        "held",
        "Feature: Held\n  Scenario: later\n    Then nobody bound this\n",
    );
    let ran = held.run(&[]);
    assert_eq!(
        (
            ran.code,
            times(&ran, &all_unmet("", 1, " and the rest are skipped"))
        ),
        (Some(101), 1)
    );
}

fn a_selection_that_reaches_only_unmet_scenarios_is_red() {
    let s = two("no");
    let rest = " and the rest are skipped";
    for (args, under) in [
        (&["confined"][..], " under the name filter \"confined\""),
        (
            &["confined", "--skip", "zebra"],
            " under the name filter \"confined\"",
        ),
        (&["--skip", "is saved"], " under the name filter"),
    ] {
        s.run(args).is(101, &[UNMET, &all_unmet(under, 1, rest)]);
        assert_eq!(s.manifest_text(), OLDER);
    }
    // With a parked scenario reached too, the older line stands.
    let s = Suite::new().need("sandbox", SANDBOX, "no").feature(
        "sandbox",
        "Sandboxed runs",
        "",
        &[
            (CONFINED, "@needs:sandbox", "it runs"),
            ("a sandboxed run is parked", "@skip", "it runs"),
            (SAVED, "", "it runs"),
        ],
    );
    s.run(&["a sandboxed run"]).is(
        101,
        &[UNMET, "the filter \"a sandboxed run\" matched only ignored scenarios in features; no scenario ran"],
    );
}

// --- The tag ----------------------------------------------------------------------------

fn a_near_miss_of_a_need_tag_refuses_the_whole_file() {
    for (line, what) in [
        ("@needs:Sandbox", "the tag @needs:Sandbox"),
        (
            "@needs:sandbox windows",
            "the word windows on this tag line",
        ),
        // Near misses only where the need is declared.
        ("@needs-sandbox", "the tag @needs-sandbox"),
        ("@smoke @need-sandbox", "the tag @need-sandbox"),
        ("@requires:sandbox", "the tag @requires:sandbox"),
    ] {
        let s = Suite::new()
            .manifest()
            .need("sandbox", SANDBOX, "yes")
            .feature(
                "sandbox",
                "Sandboxed runs",
                "",
                &[
                    (CONFINED, line, "the write is refused"),
                    ("other", "@needs:sandbox", "the write is refused"),
                ],
            )
            .feature(
                "tally",
                "Tally",
                "",
                &[("adds up", "@needs:sandbox", "it adds up")],
            );
        let refusal = format!("features/sandbox.feature:3: error[near-miss-need-tag]: {what} looks like a need tag and is not one. Write a need tag as @needs: and the need's name, in lowercase letters, digits and hyphens, beginning with a letter, such as @needs:sandbox; put each tag after its own @.");
        for args in [&[][..], &["adds up"], &["--list"], &["--ignored"]] {
            let ran = s.run(args);
            assert_eq!(
                (ran.code, times(&ran, &refusal)),
                (Some(101), 1),
                "{line} {args:?}: {}{}",
                ran.stdout,
                ran.stderr
            );
            assert_eq!(
                times(&ran, CONFINED) + times(&ran, ":: other"),
                0,
                "{}",
                ran.stdout
            );
        }
        let ran = s.run(&[]);
        assert_eq!(outcome(&ran, "sandbox :: parses"), ["FAILED"]);
        assert_eq!(s.ran(), ["^it adds up$"], "the other file runs");
        assert_eq!(s.manifest_text(), OLDER);
    }
}

/// The scenarios this host did not run are named whatever else is wrong.
fn an_unmet_scenario_is_named_beside_a_refusal_of_another_file() {
    let s = two("no").feature("tally", "Tally", "", &[("adds up", "@needs", "it adds up")]);
    let ran = s.run(&[]);
    ran.is(101, &[UNMET]);
    assert_eq!(times(&ran, "error[near-miss-need-tag]"), 1);
}

fn a_project_that_declares_no_need_hears_nothing_of_needs() {
    let scenarios = [
        (SAVED, "@needs-review @requires:sandbox", "it runs"),
        ("parked", "@skip", "it runs"),
    ];
    let s = Suite::new()
        .manifest()
        .feature("sandbox", "Sandboxed runs", "", &scenarios);
    let ran = s.run(&[]);
    ran.is(0, &[]);
    assert_eq!(times(&ran, "need") + times(&ran, "unmet"), 0);
    assert_eq!(
        s.manifest_text(),
        account(&[("parked", "skipped"), (SAVED, "passed")])
    );
    // The same tags beside another declared need are ordinary ones too.
    let s = two("yes").feature("tally", "Tally", "", &scenarios);
    let s = s.need("reviewer", "Somebody has to look at it.", "yes");
    let ran = s.run(&["Tally"]);
    assert!(times(&ran, "the tag @requires:sandbox looks like a need tag") == 1);
}

// --- Added after the first review ------------------------------------------------

/// D139 and D61: a fault of a tag is said in place of `host-lacks-need`, which
/// the sibling judges after the tags.
fn a_host_said_to_have_everything_hides_no_fault_of_a_file() {
    for (tags, refusal) in [
        (
            "@needs:other",
            "features/tally.feature:3: error[undeclared-need]: the tag @needs:other",
        ),
        (
            "@needs:Sandbox",
            "features/tally.feature:3: error[near-miss-need-tag]: the tag @needs:Sandbox",
        ),
        (
            "@needs-sandbox",
            "features/tally.feature:3: error[near-miss-need-tag]: the tag @needs-sandbox",
        ),
    ] {
        let s = two("no").say(&["every"]).feature(
            "tally",
            "Tally",
            "",
            &[("adds up", tags, "it adds up")],
        );
        for (what, args) in SELECTIONS {
            let ran = s.run(args);
            assert_eq!(
                (
                    ran.code,
                    times(&ran, refusal),
                    times(&ran, "host-lacks-need")
                ),
                (Some(101), 1, 0),
                "{tags} {what}: {}{}",
                ran.stdout,
                ran.stderr
            );
            assert_eq!(s.manifest_text(), OLDER);
        }
    }
    // The other faults of a file that are on record, too.
    for (bytes, name) in [
        (
            "Feature: C\u{200b}\n".as_bytes(),
            "error[invisible-character]",
        ),
        (&b"Feature: C\xff\n"[..], "error[not-utf8]"),
    ] {
        let s = two("no").say(&["every"]);
        std::fs::write(s.project.dir.join("features/c.feature"), bytes).expect("a file");
        let ran = s.run(&["is saved"]);
        assert_eq!(
            (ran.code, times(&ran, name), times(&ran, "host-lacks-need")),
            (Some(101), 1, 0),
            "{name}: {}{}",
            ran.stdout,
            ran.stderr
        );
    }
    // A file that does not parse is on record too: it is said, and the host's
    // lack is not, under every selection.
    let mut s = two("no").say(&["every"]);
    s.file("bad", "no feature here\n");
    for (what, args) in SELECTIONS {
        let ran = s.run(args);
        assert_eq!(
            (
                ran.code,
                times(&ran, "bad.feature"),
                times(&ran, "host-lacks-need")
            ),
            (Some(101), 1, 0),
            "{what}: {}{}",
            ran.stdout,
            ran.stderr
        );
        assert_eq!(s.manifest_text(), OLDER);
    }
    // Beside such a file the other scenarios run, and the one that lacks the
    // need is left unmet (README, "Host needs").
    let mut s = two("no").say(&["every"]);
    s.file("bad", "no feature here\n");
    let ran = s.run(&[]);
    assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
    assert_eq!(s.ran(), ["^the counter is 1$"]);
    assert_eq!(
        outcome(&ran, "Sandboxed runs :: a sandboxed run is confined"),
        ["unmet ignored"]
    );
    // And a file that cannot be read: a folder under a feature file's name.
    let s = two("no").say(&["every"]);
    std::fs::create_dir(s.project.dir.join("features/d.feature")).expect("a folder");
    let ran = s.run(&["is saved"]);
    assert_eq!(
        (
            ran.code,
            times(&ran, "cannot read "),
            times(&ran, "host-lacks-need")
        ),
        (Some(101), 1, 0),
        "{}{}",
        ran.stdout,
        ran.stderr
    );
}

/// The fault of a file is found where the run found the file, also after the
/// check of a need changed the working folder: a relative feature folder is
/// resolved once (D174).
fn a_check_that_moves_hides_no_fault_of_a_file() {
    let mut s = two("moves features").say(&["every"]);
    s.file("c", "Feature: C\u{200b}\n");
    for (what, args) in SELECTIONS {
        let ran = s.run(args);
        let refusal = "features/c.feature:1: error[invisible-character]";
        assert_eq!(
            (
                ran.code,
                times(&ran, refusal),
                times(&ran, "host-lacks-need")
            ),
            (Some(101), 1, 0),
            "{what}: {}{}",
            ran.stdout,
            ran.stderr
        );
    }
}

/// D77: a check that moves the working folder, over files with no fault, loses
/// no lacking need of a host said to have everything.
fn a_check_that_moves_leaves_the_lacking_need_of_a_host_said_to_have_everything() {
    let s = two("moves features").say(&["every"]);
    for (what, args) in SELECTIONS {
        let ran = s.run(args);
        assert_eq!(
            (ran.code, times(&ran, "error[host-lacks-need]")),
            (Some(101), 1),
            "{what}: {}{}",
            ran.stdout,
            ran.stderr
        );
        assert_eq!(s.ran(), [""; 0], "{what}");
        assert_eq!(s.manifest_text(), OLDER, "{what}");
    }
}

/// D48, D50: nextest starts a process for a scenario only when its listing
/// showed no `[unmet]`; a check that then answers no must not end it with 0.
fn a_nextest_process_whose_scenario_is_unmet_after_all_is_red() {
    let s = two("no");
    let name = "Sandboxed runs :: a sandboxed run is confined";
    let under = format!(" under the name filter \"{name}\"");
    let ran = nextest(&s, &["--exact", name]);
    ran.is(
        101,
        &[UNMET, &all_unmet(&under, 1, " and the rest are skipped")],
    );
    nextest(&s, &["--exact", name, "--list"]).is(0, &[]);
}

/// D50: one need has one answer in one process.
fn a_need_that_answers_twice_differently_in_one_process_is_refused() {
    let s = two("turn").unsupervised("two");
    let ran = s.run(&[]);
    let said = format!("{LINE_8}: error[duplicate-need]: the need \"sandbox\" is declared a second time; the first declaration is at {LINE_8}. A need has one declaration: keep one.");
    assert_eq!(
        (ran.code, times(&ran, &said)),
        (Some(0), 1),
        "{}{}",
        ran.stdout,
        ran.stderr
    );
    assert_eq!(s.asked(), ["sandbox", "sandbox"]);
    let failed: Vec<&str> = ran
        .stdout
        .lines()
        .filter(|l| l.starts_with("failed: "))
        .collect();
    assert_eq!(failed, ["failed: false", "failed: true"], "{}", ran.stdout);
    // The same answer twice is one declaration.
    let ran = two("yes").unsupervised("two").run(&[]);
    assert_eq!(times(&ran, "failed: false"), 2, "{}", ran.stdout);
}

/// D61, and the order of the sibling: of two faults of tags in one file, the
/// first in the order of the lines is the refusal, and nothing of the file runs.
fn of_two_faults_of_tags_in_one_file_the_first_line_is_refused() {
    let undeclared = "features/sandbox.feature:3: error[undeclared-need]: the tag @needs:admin";
    let near = "features/sandbox.feature:3: error[near-miss-need-tag]: the tag @needs-sandbox";
    for (first, second, refusal) in [
        ("@needs:admin", "@needs-sandbox", undeclared),
        ("@needs-sandbox", "@needs:admin", near),
    ] {
        let s = two("yes").feature(
            "sandbox",
            "Sandboxed runs",
            "",
            &[
                ("one", first, "it runs"),
                ("two", second, "it runs"),
                ("three", "", "it runs"),
            ],
        );
        let ran = s.run(&[]);
        assert_eq!(
            (ran.code, times(&ran, refusal), times(&ran, "error[")),
            (Some(101), 1, 1),
            "{}{}",
            ran.stdout,
            ran.stderr
        );
        assert_eq!(outcome(&ran, "sandbox :: parses"), ["FAILED"]);
        assert_eq!(s.ran(), [""; 0]);
    }
}

/// D119, A1: a folder given as an absolute path puts no machine path in a place.
fn a_folder_given_as_an_absolute_path_still_gives_relative_places() {
    let base = two("no");
    let dir = base.project.dir.join("features");
    let s = base
        .say(&["dir", dir.to_str().expect("a path")])
        .feature("tally", "Tally", "", &[("adds up", "@needs", "it adds up")])
        .feature(
            "zed",
            "Zed",
            "",
            &[("last", "@needs-sandbox", "it adds up")],
        );
    let ran = s.run(&[]);
    ran.is(101, &[UNMET]);
    for place in ["features/tally.feature:3", "features/zed.feature:3"] {
        let line = format!("\n{place}: error[near-miss-need-tag]");
        assert!(ran.stdout.contains(&line), "{line}\n{}", ran.stdout);
    }
    let s = s.feature("u", "U", "", &[("u", "@needs:other", "it adds up")]);
    let ran = s.run(&[]);
    let line = "\nfeatures/u.feature:3: error[undeclared-need]";
    assert!(ran.stdout.contains(line), "{}", ran.stdout);
}

/// The same, where the folder, the manifest or both are given through a link
/// to the project and the working folder is the real one, as macOS has it for
/// every project in its temporary folder. The places, the manifest's rows and
/// the place of a foreign file under the pending name are as with plain names.
#[cfg(unix)]
fn a_folder_or_a_manifest_given_through_a_link_still_gives_relative_places() {
    use project::MANIFEST;
    for (folder_by_link, manifest_by_link) in [(true, false), (false, true), (true, true)] {
        let mut s = without_need().need("sandbox", SANDBOX, "no");
        let link = s.project.dir.with_file_name("link");
        std::os::unix::fs::symlink(&s.project.dir, &link).expect("make the link");
        let at = |name: &str| link.join(name).to_str().expect("a path").to_string();
        if folder_by_link {
            s.add(&["dir", &at("features")]);
        }
        if manifest_by_link {
            s.add(&["manifest-at", &at(MANIFEST)]);
        }
        s.run(&[]).is(0, &[UNMET]);
        assert_eq!(
            s.project.read(MANIFEST),
            account(&[(CONFINED, "unmet"), (SAVED, "passed")]),
        );
        s.project
            .write(&format!("{MANIFEST}.pending"), "my own notes");
        let ran = s.run(&[]);
        let line = format!("\n{MANIFEST}.pending: error[foreign-pending-file]");
        assert!(ran.stdout.contains(&line), "{line}\n{}", ran.stdout);
    }
}

fn all_unmet_names_each_need_and_the_rest_only_when_there_is_one() {
    let s = Suite::new()
        .need("sandbox", SANDBOX, "no")
        .need("windows", "Only Windows does this.", "no")
        .feature(
            "sandbox",
            "Sandboxed runs",
            "",
            &[
                (CONFINED, "@needs:sandbox", "it runs"),
                (SAVED, "@needs:windows", "it runs"),
            ],
        );
    let said = "error[all-unmet]: no scenario ran in \"features\": 2 scenario(s) need what this host lacks (sandbox, windows). A run in which nothing ran is never green. Run it on a host that has sandbox, windows, or choose other scenarios.";
    let ran = s.run(&[]);
    assert_eq!(times(&ran, said), 1, "{}", ran.stdout);
    let ran = s.run(&["Sandboxed"]);
    let filtered = said.replace(
        "\"features\":",
        "\"features\" under the name filter \"Sandboxed\":",
    );
    assert_eq!(
        ran.said().last(),
        Some(&filtered.as_str()),
        "{}",
        ran.stderr
    );
}

/// A folder name that JSON escapes, as the sibling writes it.
#[cfg(unix)]
fn all_unmet_writes_the_folder_as_a_json_string() {
    let s = Suite::new()
        .need("sandbox", SANDBOX, "no")
        .say(&["dir", "say\"hi\\"]);
    std::fs::create_dir(s.project.dir.join("say\"hi\\")).expect("make the folder");
    s.project.write(
        "say\"hi\\/a.feature",
        "Feature: A\n  @needs:sandbox\n  Scenario: a\n    Then it runs\n",
    );
    let s = s.say(&["bind", "a", "^it runs$", "pass"]);
    let ran = s.run(&[]);
    assert_eq!(
        times(&ran, "no scenario ran in \"say\\\"hi\\\\\": 1 scenario(s)"),
        1,
        "{}",
        ran.stdout
    );
}

/// D139 before D38: whether the host can run it is not known.
fn a_scenario_with_a_lacking_and_an_undeclared_need_fails() {
    let s = two("no").feature(
        "tally",
        "Tally",
        "",
        &[("adds up", "@needs:sandbox @needs:other", "it adds up")],
    );
    let ran = s.run(&[]);
    assert_eq!(ran.code, Some(101));
    assert_eq!(outcome(&ran, "Tally :: adds up"), ["FAILED"]);
}

fn a_users_text_stays_on_one_line() {
    let ran = two("yes").need("Bad\\nName", "Two words.", "yes").run(&[]);
    let said = "error[invalid-need-name]: the need name \"Bad\\nName\" cannot be written";
    assert_eq!(times(&ran, said), 1, "{}", ran.stderr);
    let ran = two("panic a\\r\\nb").run(&[]);
    let said = "raised an error: a\\nb. A need is never";
    assert_eq!(times(&ran, said), 1, "{}", ran.stdout);
}

/// D144: a tag with a colon and nothing before it is not "another word".
fn a_tag_with_no_word_before_its_colon_is_an_ordinary_tag() {
    let s = two("yes").feature(
        "tally",
        "Tally",
        "",
        &[(
            "adds up",
            "@:sandbox @a:b:sandbox @Needs-sandbox",
            "it adds up",
        )],
    );
    s.run(&[]).is(0, &[]);
}

fn an_explanation_that_ends_a_sentence_gets_no_full_stop() {
    let s = without_need().need("sandbox", "Is there a sandbox here?", "no");
    let line = UNMET.replace(SANDBOX, "Is there a sandbox here?");
    s.run(&[]).is(0, &[&line]);
}

// --- Added after the second read -------------------------------------------------

/// D48, D50: a label is part of the name nextest asks for, and `[unmet]` is the
/// one a check decides. A process whose label differs from the listing's ran
/// nothing and must not end with 0.
fn a_nextest_process_whose_label_changed_since_the_listing_is_red() {
    let name = "Sandboxed runs :: a sandboxed run is confined";
    let tagged = |tags: &str, answer: &str| {
        Suite::new().need("sandbox", SANDBOX, answer).feature(
            "sandbox",
            "Sandboxed runs",
            "",
            &[(CONFINED, tags, "it runs"), (SAVED, "", "it runs")],
        )
    };
    // The listing's check answered yes, this process's answers no.
    for (tags, label, more) in [
        ("@todo @needs:sandbox", "[todo]", None),
        ("@skip @needs:sandbox", "[skip]", Some("--ignored")),
    ] {
        let asked = format!("{label} {name}");
        let under = format!(" under the name filter \"{asked}\"");
        let mut args = vec!["--exact", asked.as_str()];
        args.extend(more);
        let ran = nextest(&tagged(tags, "no"), &args);
        // Under `--ignored` no line about the scenario is added, as for a body
        // that runs.
        let refusal = all_unmet(&under, 1, " and the rest are skipped");
        let mut said = vec![UNMET, refusal.as_str()];
        if more.is_some() {
            said.remove(0);
        }
        ran.is(101, &said);
    }
    // The listing's check answered no (`--run-ignored`), this one's yes.
    let asked = format!("[unmet] {name}");
    for tags in ["@needs:sandbox", "@todo @needs:sandbox"] {
        let s = tagged(tags, "yes");
        let ran = nextest(&s, &["--exact", &asked, "--ignored"]);
        assert_eq!(ran.code, Some(101), "{}{}", ran.stdout, ran.stderr);
        assert_eq!(
            times(&ran, "ran no scenario in features"),
            1,
            "{}",
            ran.stderr
        );
        assert_eq!(s.ran(), [""; 0]);
        // Without `--ignored` too: the scenario is under no name this process
        // was asked for, so none was reached and left parked.
        let ran = nextest(&s, &["--exact", &asked]);
        assert_eq!(
            times(&ran, "ran no scenario in features"),
            1,
            "{}",
            ran.stderr
        );
    }
    // A name this process does not hold at all is another directory's.
    let saved = "[todo] Sandboxed runs :: the counter is saved";
    for asked in ["[todo] Tally :: adds up", "Tally :: adds up", saved] {
        nextest(&tagged("@needs:sandbox", "no"), &["--exact", asked]).is(0, &[]);
    }
    // The name as this process holds it is one scenario, said once; and
    // without nextest another label is a filter that ran nothing.
    let ran = nextest(&two("no"), &["--exact", &asked]);
    assert_eq!(times(&ran, UNMET), 1, "{}", ran.stderr);
    let ran = two("no").run(&["--exact", &format!("[todo] {name}")]);
    assert_eq!(
        times(&ran, "ran no scenario in features"),
        1,
        "{}",
        ran.stderr
    );
}

/// D61: one `undeclared-need` for a folder, also when the file that holds the
/// first one is refused whole for a near miss further down.
fn one_undeclared_need_is_said_for_a_folder() {
    let s = Suite::new()
        .need("sandbox", SANDBOX, "yes")
        .feature(
            "a",
            "A",
            "",
            &[
                ("one", "@needs:admin", "it runs"),
                ("two", "@needs-sandbox", "it runs"),
            ],
        )
        .feature(
            "b",
            "B",
            "",
            &[
                ("three", "@needs:zebra", "it runs"),
                ("four", "@needs:sandbox", "it runs"),
            ],
        );
    for args in [&[][..], &["four"]] {
        let ran = s.run(args);
        assert_eq!(
            (
                ran.code,
                times(
                    &ran,
                    "features/a.feature:3: error[undeclared-need]: the tag "
                ),
                times(&ran, "error[") - times(&ran, "error[undeclared-need]: this scenario ")
            ),
            (Some(101), 1, 1),
            "{args:?}: {}{}",
            ran.stdout,
            ran.stderr
        );
    }
}

/// D48: `all-unmet` says that every scenario is one this host cannot run. A
/// file that gave no scenarios leaves that unknown, and is red by itself.
fn all_unmet_is_not_claimed_beside_a_file_that_gave_no_scenarios() {
    for bytes in [
        &b"Feature: B\n  @needs:Sandbox\n  Scenario: typo\n    Then it runs\n"[..],
        b"Feature: B\n  @needs-sandbox\n  Scenario: typo\n    Then it runs\n",
        "Feature: B\u{200b}\n".as_bytes(),
        b"Feature: B\xff\n",
        b"no feature here\n",
    ] {
        let s = Suite::new()
            .manifest()
            .need("sandbox", SANDBOX, "no")
            .feature("a", "A", "", &[("boxed", "@needs:sandbox", "it runs")]);
        std::fs::write(s.project.dir.join("features/b.feature"), bytes).expect("a file");
        let ran = s.run(&[]);
        assert_eq!(
            (ran.code, times(&ran, "error[all-unmet]")),
            (Some(101), 0),
            "{}{}",
            ran.stdout,
            ran.stderr
        );
        assert_eq!(outcome(&ran, "b :: parses"), ["FAILED"]);
        assert_eq!(s.manifest_text(), OLDER);
    }
}

// --- The entry points below run() -----------------------------------------------------------

fn run_with_reports_what_run_prints() {
    let s = two("no").unsupervised("seam");
    let ran = s.run(&["confined"]);
    let line = all_unmet(
        " under the name filter \"confined\"",
        1,
        " and the rest are skipped",
    );
    let prefix = project::PREFIX;
    assert!(
        ran.stdout
            .contains(&format!("refusal: {:?}", Some(format!("{prefix}{line}")))),
        "{}",
        ran.stdout
    );
    assert!(
        ran.stdout
            .contains(&format!("note: {:?}", Some(format!("{prefix}{UNMET}")))),
        "{}",
        ran.stdout
    );
    let ran = s.run(&[]);
    assert!(
        ran.stdout.contains("refusal: None\nnote: Some("),
        "{}",
        ran.stdout
    );
}

fn build_trials_gives_the_trials_of_a_full_run() {
    let ran = two("no")
        .need("administrator", "Only an administrator may.", "no")
        .unsupervised("trials")
        .run(&[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    for line in [
        "trial [unmet] Sandboxed runs :: a sandboxed run is confined true",
        "trial [] Sandboxed runs :: the counter is saved false",
        "trial [] refused: unused-need false",
    ] {
        assert!(ran.stdout.contains(line), "{line}\n{}", ran.stdout);
    }
}

// --- What a tag line holds (A-22, ruled 2026-12-29) -------------------------------

/// Two scenarios under one tag line, and a second file that is as it should be.
fn tag_line(line: &str) -> Suite {
    Suite::new()
        .manifest()
        .feature(
            "sandbox",
            "Sandboxed runs",
            "",
            &[("first", line, "it runs"), ("second", "", "it runs")],
        )
        .feature("tally", "Tally", "", &[("adds up", "", "it adds up")])
}

fn a_scenario_behind_a_comment_on_a_tag_line_runs() {
    let s = tag_line("@smoke # @skip was here once");
    let ran = s.run(&[]);
    ran.is(0, &[]);
    assert_eq!(outcome(&ran, "Sandboxed runs :: first"), ["ok"]);
    assert_eq!(s.ran(), ["^it adds up$", "^it runs$", "^it runs$"]);
    let mut rows = account(&[("first", "passed"), ("second", "passed")]);
    rows.push_str("{\"file\":\"tally.feature\",\"title\":\"adds up\",\"status\":\"passed\"}\n");
    assert_eq!(s.manifest_text(), rows);
}

fn a_line_of_prose_that_begins_like_a_tag_refuses_the_file() {
    let s = tag_line("@skip this one fails on Mondays");
    let ran = s.run(&[]);
    // A plain parse error names the file as the folder listing gives it, with
    // the separator of the system.
    let file = std::path::Path::new("features").join("sandbox.feature");
    let refusal = format!("{}:3: the word this on this tag line is not a tag — a line that begins with @ holds only tags, each with its own @; begin a line of prose with another word", file.display());
    let all = format!("{}\n{}", ran.stdout, ran.stderr);
    assert_eq!(ran.code, Some(101), "{all}");
    assert_eq!(times(&ran, &refusal), 1, "{all}");
    assert_eq!(times(&ran, "[skip]"), 0, "{all}");
    assert_eq!(s.ran(), ["^it adds up$"], "{all}");
    assert_eq!(s.manifest_text(), OLDER, "{all}");
}

fn main() {
    suite::child_mode();
    evidence::on_panic();
    macro_rules! cases {
        ($($name:ident),* $(,)?) => {
            vec![$(Trial::test(stringify!($name).replace('_', " "), || { $name(); Ok(()) })),*]
        };
    }
    let cases = cases![
        an_unmet_scenario_is_not_run_and_the_run_says_why,
        a_host_that_has_the_need_runs_the_scenario,
        every_lacking_need_is_named_once_in_the_order_of_the_tags,
        an_outlines_tag_reaches_every_row,
        an_unmet_scenario_under_each_selection,
        what_outranks_an_unmet_scenario_and_what_it_outranks,
        an_undeclared_need_is_red_in_every_run,
        an_unused_need_is_red_in_a_full_run_only,
        an_unused_need_is_not_claimed_beside_a_file_nobody_could_read,
        a_check_that_gives_no_answer_is_red_and_nothing_runs,
        a_check_that_ends_the_process_is_red,
        a_need_declared_twice_is_refused_naming_both_places,
        a_declaration_nobody_can_use_is_refused,
        a_refused_declaration_that_the_project_catches_is_red,
        a_declaration_whose_place_is_not_found_says_so,
        a_host_said_to_have_everything,
        a_run_in_which_this_host_runs_no_scenario_is_red,
        a_selection_that_reaches_only_unmet_scenarios_is_red,
        a_near_miss_of_a_need_tag_refuses_the_whole_file,
        an_unmet_scenario_is_named_beside_a_refusal_of_another_file,
        a_project_that_declares_no_need_hears_nothing_of_needs,
        run_with_reports_what_run_prints,
        build_trials_gives_the_trials_of_a_full_run,
        a_host_said_to_have_everything_hides_no_fault_of_a_file,
        a_check_that_moves_hides_no_fault_of_a_file,
        a_check_that_moves_leaves_the_lacking_need_of_a_host_said_to_have_everything,
        a_nextest_process_whose_scenario_is_unmet_after_all_is_red,
        a_need_that_answers_twice_differently_in_one_process_is_refused,
        of_two_faults_of_tags_in_one_file_the_first_line_is_refused,
        a_folder_given_as_an_absolute_path_still_gives_relative_places,
        all_unmet_names_each_need_and_the_rest_only_when_there_is_one,
        a_scenario_with_a_lacking_and_an_undeclared_need_fails,
        a_users_text_stays_on_one_line,
        a_tag_with_no_word_before_its_colon_is_an_ordinary_tag,
        an_explanation_that_ends_a_sentence_gets_no_full_stop,
        a_nextest_process_whose_label_changed_since_the_listing_is_red,
        one_undeclared_need_is_said_for_a_folder,
        all_unmet_is_not_claimed_beside_a_file_that_gave_no_scenarios,
        a_scenario_behind_a_comment_on_a_tag_line_runs,
        a_line_of_prose_that_begins_like_a_tag_refuses_the_file,
    ];
    #[cfg(unix)]
    let cases = {
        let mut cases = cases;
        cases.extend(cases![
            all_unmet_writes_the_folder_as_a_json_string,
            a_folder_or_a_manifest_given_through_a_link_still_gives_relative_places,
        ]);
        cases
    };
    libtest_mimic::run(&Arguments::from_args(), cases).exit()
}
