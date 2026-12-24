// Steps for invisible-characters.feature and more-refused-characters.feature
// (D15, D16, D65, D137, D149, D150), the Rust runner's half of every
// "both runners" line. Included by tests/features-0.13.rs as a module.
//
// Each When "each runner reads the file" reads the file through every door of
// this runner that can: the parser and the linter (text only: for bytes that
// are not UTF-8 they cannot be a door, and `decode_feature` is), and the
// runner's own door, a child process that runs the folder as a test target
// would (its output is what a user sees). The expected words are written
// here, from the fixed sentence and the name the vendored table gives, never
// from the code under test. The whole tables are proved by
// tests/invisible-characters.rs.

use std::fs;

use gherkin_cargo_test::{
    decode_feature, lint_feature, parse_feature, DataTable, Features, GherkinSyntaxError,
    LintFinding, LintRule, ParsedFeature, StepRegistry,
};

use crate::evidence::{Command, Folder};

pub const CHILD_VAR: &str = "GCT_CHARACTERS_013_CHILD";
const TABLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/invisible-characters/refused.tsv"
);

/// The lines of a file with none of the refused characters (the layout the
/// rows' line and column numbers refer to).
const BASE: [&str; 9] = [
    "Feature: Counter",
    "  @smoke",
    "  Scenario: Add one",
    "    Given the counter is 5",
    "    And the counter is 5",
    "      | one | two |",
    "  # a note about the counter",
    "",
    "  # the last line of the file",
];

const OLDER: &str = "older manifest\n";

// --- The child: this binary again, run as a test target would be ---------------

/// Child mode: run `counter.feature` and `other.feature` of the working
/// directory, with a manifest asked for beside it. `counter`'s step prints
/// what it is given; `other` is a fine file whose scenario must still run.
pub fn child_mode() {
    if std::env::var_os(CHILD_VAR).is_none() {
        return;
    }
    Features::new(".")
        .manifest("../manifest.ndjson")
        .feature("counter", |reg: &mut StepRegistry<()>| {
            reg.define(r"^the counter is (\d+)$", |_, a, t| {
                let cells = t.map(DataTable::raw).unwrap_or_default();
                println!("RAN\tcounter\t{}\t{cells:?}", a[0]);
            });
        })
        .feature("other", |reg: &mut StepRegistry<()>| {
            reg.define(r"^the other step$", |_, _, _| println!("RAN\tother"));
        })
        .run()
}

struct Door {
    code: Option<i32>,
    out: String,
    manifest_kept: bool,
    /// The folder of the run, kept until the scenario is over.
    _folder: Folder,
}

fn door(file_bytes: &[u8]) -> Door {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "gct-characters-013-{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let dir = root.join("f");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&dir).expect("mkdir");
    let folder = Folder::new(root.clone());
    fs::write(root.join("manifest.ndjson"), OLDER).expect("older manifest");
    fs::write(dir.join("counter.feature"), file_bytes).expect("write the file");
    fs::write(
        dir.join("other.feature"),
        "Feature: Other\n  Scenario: Other one\n    Given the other step\n",
    )
    .expect("write the other file");
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("ABDD_")
            || k.starts_with("NEXTEST")
            || k == "GITHUB_ACTIONS"
            || k == "CLAUDECODE"
            || k == "NO_COLOR"
            || k == "CLICOLOR"
            || k == "CLICOLOR_FORCE"
            || k == "TERM"
            || k == "RUST_BACKTRACE"
        {
            cmd.env_remove(k.as_ref());
        }
    }
    let out = cmd
        .current_dir(&dir)
        .env(CHILD_VAR, "1")
        .args(["--test-threads", "1"])
        .output()
        .expect("spawn the child");
    Door {
        code: out.status.code(),
        out: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        manifest_kept: fs::read_to_string(root.join("manifest.ndjson"))
            .ok()
            .as_deref()
            == Some(OLDER),
        _folder: folder,
    }
}

// --- The world ----------------------------------------------------------------------

#[derive(Default)]
pub struct W {
    bytes: Vec<u8>,
    code: u32,
    line: usize,
    column: usize,
    /// What the file must read as, when it is read: title, scenario, steps.
    expect: Option<ParsedFeature>,
    parsed: Option<Result<ParsedFeature, GherkinSyntaxError>>,
    linted: Vec<LintFinding>,
    decoded: Option<Result<(), GherkinSyntaxError>>,
    door: Option<Door>,
}

impl W {
    fn door(&self) -> &Door {
        self.door
            .as_ref()
            .expect("the runner's door has read the file")
    }
    fn parse_error(&self) -> &GherkinSyntaxError {
        match self.parsed.as_ref().expect("the parser read the file") {
            Err(e) => e,
            Ok(_) => panic!("the parser read a file it must refuse"),
        }
    }
}

fn each_runner_reads_the_file(w: &mut W) {
    w.door = Some(door(&w.bytes));
    w.decoded = Some(decode_feature(&w.bytes, "counter.feature").map(|_| ()));
    if let Ok(text) = std::str::from_utf8(&w.bytes) {
        w.parsed = Some(parse_feature(text, "counter.feature"));
        w.linted = lint_feature(text, "counter.feature");
    }
}

fn ran_lines(w: &W) -> Vec<String> {
    w.door()
        .out
        .lines()
        .filter_map(|l| l.split_once("RAN\t").map(|p| p.1.to_string()))
        .collect()
}

// --- The expected words, written here --------------------------------------------------

/// The name the table gives a character: from the first of its rows.
fn name_of(code: u32) -> String {
    let table = fs::read_to_string(TABLE).expect("read refused.tsv");
    let head = format!("U+{code:04X}\t");
    let row = table
        .lines()
        .find(|l| l.starts_with(&head))
        .unwrap_or_else(|| panic!("U+{code:04X} is not in refused.tsv"));
    let message = row.rsplit('\t').next().expect("a message");
    let at = message.find(" holds ").expect("holds") + " holds ".len();
    let said = &message[at..];
    let said = said.split_once(", a character").expect("the sentence").0;
    said.strip_prefix(&format!("U+{code:04X} "))
        .expect("the number")
        .to_string()
}

fn expected(code: u32, line: usize, column: usize) -> String {
    format!(
        "counter.feature:{line}: error[invisible-character]: column {column} holds U+{code:04X} {}, \
         a character a reader cannot see for what it is. Nothing from this file runs. \
         Remove or replace it; a text that needs it names it by its number and builds it in step code.",
        name_of(code)
    )
}

/// The failure text of `counter :: parses` in the child's output.
fn door_message(w: &W) -> String {
    let out = &w.door().out;
    let head = "---- counter :: parses ----\n";
    let at = out
        .find(head)
        .unwrap_or_else(|| panic!("the runner's check trial did not fail:\n{out}"))
        + head.len();
    let rest = &out[at..];
    // Up to the next block or the closing list, not the first blank line.
    let end = ["\n\n---- ", "\n\n\nfailures:"]
        .iter()
        .filter_map(|m| rest.find(m))
        .min()
        .unwrap_or(rest.len());
    rest[..end].to_string()
}

// --- The files the Givens describe ---------------------------------------------------------

/// `ch` inserted at 1-based `column` of `line` of the layout; a line past its
/// end is padded with spaces only when it is the last line.
fn file_with(ch: char, line: usize, column: usize) -> String {
    let mut lines: Vec<Vec<char>> = BASE.iter().map(|l| l.chars().collect()).collect();
    let last = line == lines.len();
    let chars = &mut lines[line - 1];
    assert!(
        last || column - 1 < chars.len(),
        "column {column} is past line {line}"
    );
    while chars.len() < column - 1 {
        chars.push(' ');
    }
    chars.insert(column - 1, ch);
    lines
        .iter()
        .map(|l| l.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn code_of(said: &str) -> u32 {
    match said {
        "a carriage return not followed by a line feed" => 0x0D,
        "`U+FEFF` away from the start" => 0xFEFF,
        _ => {
            let hex = said
                .strip_prefix("`U+")
                .and_then(|r| r.strip_suffix('`'))
                .unwrap_or_else(|| panic!("cannot read the character {said:?}"));
            u32::from_str_radix(hex, 16).expect("hex")
        }
    }
}

fn place_line(place: &str) -> Option<usize> {
    Some(match place {
        "in a scenario title" => 3,
        "in a tag line" => 2,
        "in a table cell" => 6,
        "in a comment line" => 7,
        "as the last character of the file" => 9,
        "as a second byte-order mark after the first" => 1,
        "in a step" => return None,
        other => panic!("unknown place {other:?}"),
    })
}

fn holding(w: &mut W, said: &str, place: &str, line: &str, column: &str) {
    w.code = code_of(said);
    w.line = line.parse().expect("line");
    w.column = column.parse().expect("column");
    let ch = char::from_u32(w.code).expect("a char");
    let text = if place == "as a second byte-order mark after the first" {
        assert_eq!(
            (w.code, w.column),
            (0xFEFF, 2),
            "the second mark follows the first"
        );
        format!("\u{FEFF}{ch}{}", BASE.join("\n"))
    } else {
        match place_line(place) {
            Some(want) => assert_eq!(w.line, want, "{place} is line {want} of the layout"),
            None => assert!(w.line == 4 || w.line == 5, "a step is on line 4 or 5"),
        }
        file_with(ch, w.line, w.column)
    };
    w.bytes = text.into_bytes();
}

/// A file with one scenario "Add one" and a step with a table.
const COUNTER: &str = "Feature: Counter\n  Scenario: Add one\n    Given the counter is 5\n      | one | two |\n      | 1   | 2   |\n";

fn counter_parsed(title: &str, scenario: &str) -> ParsedFeature {
    // The expected read is made of literals, not of the parser's read of the
    // file under test (second-read finding 7.1): the plain template carries
    // none of the characters under test, its read is checked against what is
    // written here, and the two names are the strings the Given passed.
    let mut p = parse_feature(COUNTER, "counter.feature").expect("the template parses");
    assert_eq!(p.feature, "Counter");
    assert_eq!(p.scenarios.len(), 1);
    assert_eq!(p.scenarios[0].name, "Add one");
    assert_eq!(p.scenarios[0].steps.len(), 1);
    assert_eq!(p.scenarios[0].steps[0].text, "the counter is 5");
    assert_eq!(
        p.scenarios[0].steps[0].table,
        Some(vec![
            vec!["one".to_string(), "two".to_string()],
            vec!["1".to_string(), "2".to_string()],
        ])
    );
    p.feature = title.to_string();
    p.scenarios[0].name = scenario.to_string();
    p
}

// --- Thens, shared --------------------------------------------------------------------------

/// "Both runners read the file and give the same steps, titles and cells."
fn reads_as_expected(w: &mut W) {
    let want = w.expect.clone().expect("the Given said what it reads as");
    let got = w
        .parsed
        .as_ref()
        .expect("the parser read the file")
        .as_ref()
        .unwrap_or_else(|e| panic!("the parser refused it: {e}"));
    assert_eq!(got.feature, want.feature);
    assert_eq!(got.scenarios, want.scenarios);
    assert_eq!(got.background, want.background);
    let errors: Vec<_> = w
        .linted
        .iter()
        .filter(|f| f.severity == gherkin_cargo_test::LintSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "the linter finds no error: {errors:?}");
    // The runner's own door: the scenario ran, with the step's text and cells.
    let s = &want.scenarios[0];
    let cells = s.steps[0].table.clone().unwrap_or_default();
    let n = s.steps[0].text.trim_start_matches("the counter is ");
    assert_eq!(
        w.door().code,
        Some(0),
        "the run is green:\n{}",
        w.door().out
    );
    assert!(
        ran_lines(w).contains(&format!("counter\t{n}\t{cells:?}")),
        "the scenario ran with its cells:\n{}",
        w.door().out
    );
    assert!(
        w.door()
            .out
            .contains(&format!("test {} :: {}", want.feature, s.name)),
        "the test is named from the title read:\n{}",
        w.door().out
    );
}

/// The refusal in the same words: the parser, the linter and the runner's
/// door each say exactly `expected`.
fn same_words(w: &mut W) {
    let want = expected(w.code, w.line, w.column);
    assert_eq!(w.parse_error().to_string(), want, "the parser");
    assert_eq!(w.parse_error().rule, "invisible-character");
    let frame = format!("counter.feature:{}: error[invisible-character]: ", w.line);
    assert_eq!(
        w.linted,
        vec![LintFinding {
            rule: LintRule::InvisibleCharacter,
            severity: gherkin_cargo_test::LintSeverity::Error,
            line: w.line,
            message: want.strip_prefix(&frame).expect("the frame").to_string(),
        }],
        "the linter says it once, without the frame"
    );
    assert_eq!(door_message(w), want, "the runner's door");
}

/// The same words as the refusal for U+2028 at that same place, apart from
/// the character it names.
fn same_words_as_line_separator(w: &mut W) {
    let mine = door_message(w);
    let theirs = expected(0x2028, w.line, w.column);
    assert_eq!(
        mine.replace(
            &format!("U+{:04X} {}", w.code, name_of(w.code)),
            "U+2028 LINE SEPARATOR"
        ),
        theirs,
        "the same words, apart from the character"
    );
    same_words(w);
}

fn names_the_place(w: &mut W, line: &str, column: &str) {
    let (line, column): (usize, usize) = (line.parse().unwrap(), column.parse().unwrap());
    assert_eq!((line, column), (w.line, w.column), "the row's own numbers");
    let said = format!(
        "counter.feature:{line}: error[invisible-character]: column {column} holds U+{:04X} {}, ",
        w.code,
        name_of(w.code)
    );
    assert!(w.parse_error().to_string().starts_with(&said));
    assert_eq!(w.parse_error().line, line);
    assert!(door_message(w).starts_with(&said), "{}", door_message(w));
}

fn no_scenario_runs(w: &mut W) {
    let d = w.door();
    assert_eq!(d.code, Some(101), "the run is red:\n{}", d.out);
    assert!(
        ran_lines(w).iter().all(|l| !l.starts_with("counter")),
        "no scenario of counter.feature ran:\n{}",
        d.out
    );
    // The other file's scenario still runs, and the older manifest stays.
    assert!(ran_lines(w).contains(&"other".to_string()), "{}", d.out);
    assert!(d.manifest_kept, "the older manifest was kept as it was");
    assert!(
        !d.out.contains("Counter :: Add one"),
        "no scenario of the file is registered:\n{}",
        d.out
    );
}

// --- invisible-characters.feature --------------------------------------------------------------

pub fn invisible_steps(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^a feature file whose first character is one byte-order mark, followed by a feature "Counter" holding one scenario$"#,
        |ctx, _, _| {
            let w = &mut ctx.world;
            w.bytes = format!("\u{FEFF}{COUNTER}").into_bytes();
            w.expect = Some(counter_parsed("Counter", "Add one"));
            // The same file without the mark gives the same read.
            let plain = parse_feature(COUNTER, "counter.feature").expect("parses");
            assert_eq!(plain, w.expect.clone().unwrap());
        },
    );
    reg.define(
        r#"^a feature file "counter\.feature" holding a feature with one scenario and none of the refused characters$"#,
        |ctx, _, _| {
            ctx.world.bytes = format!("{COUNTER}\n  # a tab:\t, a CRLF below\r\n").into_bytes();
            ctx.world.expect = Some(counter_parsed("Counter", "Add one"));
        },
    );
    reg.define(r"^each runner reads the file$", |ctx, _, _| {
        each_runner_reads_the_file(&mut ctx.world)
    });
    reg.define(
        r#"^both runners read the feature title "Counter" with no mark before it$"#,
        |ctx, _, _| {
            let w = &ctx.world;
            let p = w.parsed.as_ref().unwrap().as_ref().expect("parses");
            assert_eq!(p.feature, "Counter");
            assert!(!p.feature.contains('\u{FEFF}'));
            assert!(
                w.door().out.contains("test Counter :: Add one"),
                "the runner's test is named Counter, with no mark:\n{}",
                w.door().out
            );
        },
    );
    reg.define(
        r"^both runners give the same steps, titles and cells from (?:the file|it)$",
        |ctx, _, _| reads_as_expected(&mut ctx.world),
    );
    reg.define(
        r#"^a feature file "counter\.feature" holding (`U\+[0-9A-F]{4,6}`|a carriage return not followed by a line feed|`U\+FEFF` away from the start) in the step "the counter is 5", at line (\d+), column (\d+)$"#,
        |ctx, a, _| holding(&mut ctx.world, &a[0], "in a step", &a[1], &a[2]),
    );
    reg.define(
        r#"^a feature file "counter\.feature" holding (`U\+[0-9A-F]{4,6}`|a carriage return not followed by a line feed|`U\+FEFF` away from the start) (in a scenario title|in a tag line|in a table cell|in a comment line|as the last character of the file|as a second byte-order mark after the first), at line (\d+), column (\d+)$"#,
        |ctx, a, _| holding(&mut ctx.world, &a[0], &a[1], &a[2], &a[3]),
    );
    reg.define(
        r#"^a feature file "counter\.feature" holding (.+), (`U\+[0-9A-F]{4,6}`), (in a step|in a scenario title|in a comment line|in a table cell|in a tag line), at line (\d+), column (\d+)$"#,
        |ctx, a, _| holding(&mut ctx.world, &a[1], &a[2], &a[3], &a[4]),
    );
    reg.define(
        r"^both runners refuse the file in the same words$",
        |ctx, _, _| same_words(&mut ctx.world),
    );
    reg.define(
        r"^both runners refuse the file in the same words as the refusal for `U\+2028` at that same place, apart from the character it names$",
        |ctx, _, _| same_words_as_line_separator(&mut ctx.world),
    );
    reg.define(
        r#"^the refusal names "counter\.feature", line (\d+), column (\d+) and the character found there$"#,
        |ctx, a, _| names_the_place(&mut ctx.world, &a[0], &a[1]),
    );
    reg.define(
        r#"^no scenario from "counter\.feature" runs$"#,
        |ctx, _, _| no_scenario_runs(&mut ctx.world),
    );
    reg.define(
        r#"^a feature file "counter\.feature" whose scenario title holds the Cyrillic letter `U\+0430` where a reader sees the Latin letter "a"$"#,
        |ctx, _, _| cyrillic(&mut ctx.world),
    );
    reg.define(
        r"^both runners read the file and give the same steps, titles and cells from it$",
        |ctx, _, _| reads_as_expected(&mut ctx.world),
    );
}

fn cyrillic(w: &mut W) {
    let title = "Add \u{0430} one";
    w.bytes = COUNTER.replace("Add one", title).into_bytes();
    w.expect = Some(counter_parsed("Counter", title));
}

// --- more-refused-characters.feature ---------------------------------------------------------------

pub fn more_steps(reg: &mut StepRegistry<W>) {
    reg.define(r"^each runner reads the file$", |ctx, _, _| {
        each_runner_reads_the_file(&mut ctx.world)
    });
    reg.define(
        r#"^a feature file "counter\.feature" holding (.+), (`U\+[0-9A-F]{4,6}`), (in a step|in a scenario title|in a comment line|in a table cell|in a tag line), at line (\d+), column (\d+)$"#,
        |ctx, a, _| holding(&mut ctx.world, &a[1], &a[2], &a[3], &a[4]),
    );
    reg.define(
        r"^both runners refuse the file in the same words as the refusal for `U\+2028` at that same place, apart from the character it names$",
        |ctx, _, _| same_words_as_line_separator(&mut ctx.world),
    );
    reg.define(
        r#"^the refusal names "counter\.feature", line (\d+), column (\d+) and the character found there$"#,
        |ctx, a, _| names_the_place(&mut ctx.world, &a[0], &a[1]),
    );
    reg.define(
        r#"^no scenario from "counter\.feature" runs$"#,
        |ctx, _, _| no_scenario_runs(&mut ctx.world),
    );
    reg.define(
        r#"^a feature file "counter\.feature" whose scenario title holds an emoji followed by the variation selector `U\+FE0F`$"#,
        |ctx, _, _| {
            let title = "Add one \u{1F600}\u{FE0F}";
            ctx.world.bytes = COUNTER.replace("Add one", title).into_bytes();
            ctx.world.expect = Some(counter_parsed("Counter", title));
        },
    );
    reg.define(
        r"^both runners read the file and give the same steps, titles and cells from it$",
        |ctx, _, _| reads_as_expected(&mut ctx.world),
    );
    reg.define(
        r#"^a feature file "counter\.feature" saved in an older one-byte encoding, with a no-break space as the single byte `0xA0` in the step on line 4$"#,
        |ctx, _, _| {
            // Line 4 is "    Given the counter is 5"; the byte stands where a
            // no-break space of Latin-1 would.
            let mut bytes = BASE[..3].join("\n").into_bytes();
            bytes.extend_from_slice(b"\n    Given\xA0the counter is 5\n");
            bytes.extend_from_slice(BASE[4..].join("\n").as_bytes());
            ctx.world.bytes = bytes;
        },
    );
    reg.define(
        r#"^both runners refuse the file, naming "counter\.feature" and line 4 and saying to save the file as UTF-8$"#,
        |ctx, _, _| {
            let w = &ctx.world;
            let want = "counter.feature:4: error[not-utf8]: the file holds a sequence of bytes that is not valid UTF-8, \
                        beginning with the byte 0xA0 (a file saved in an older encoding holds bytes like it). \
                        Nothing from this file runs, and no bad byte is read as a replacement character. \
                        Save the file as UTF-8.";
            let e = w.decoded.as_ref().unwrap().as_ref().expect_err("refused");
            assert_eq!(e.to_string(), want, "the decoder the lint command uses");
            assert_eq!(e.line, 4);
            assert_eq!(door_message(w), want, "the runner's door");
            assert!(want.ends_with("Save the file as UTF-8."));
        },
    );
    reg.define(
        r"^neither runner reads the file with a replacement character in place of the bad byte$",
        |ctx, _, _| {
            let w = &ctx.world;
            // What a lossy read would give is a file the parser accepts: the
            // refusal is the only thing that keeps it from being read.
            let lossy = String::from_utf8_lossy(&w.bytes).into_owned();
            assert!(lossy.contains('\u{FFFD}'));
            assert!(parse_feature(&lossy, "counter.feature").is_ok());
            assert!(
                w.parsed.is_none(),
                "the text doors were not given the bytes"
            );
            assert!(
                !w.door().out.contains('\u{FFFD}')
                    && !ran_lines(w).iter().any(|l| l.contains('\u{FFFD}')),
                "no replacement character was read:\n{}",
                w.door().out
            );
        },
    );
}
