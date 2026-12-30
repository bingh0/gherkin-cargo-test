// The tables of 0.13.0's refused characters, the byte-order mark and files
// that are not UTF-8 (D15, D16, D65, D149, D150), run through this runner.
//
// The four tables in tests/fixtures/invisible-characters are copies of the
// JavaScript runner's (refused.tsv, accepted.tsv, names.tsv, not-utf8.tsv),
// byte for byte; tables.sha256 holds their SHA-256 and the first case fails
// when a file differs, so the copy is kept equal by a check. Each row is run
// through the parser, the linter, the lint command (every not-utf8 row, a
// sample of the others) and the runner's own door (a child process that runs
// the files as cargo would run a test target), and the whole message is
// compared, byte for byte. No dependency: the JSON strings of the tables are
// read by a small reader of this file's own, and the SHA-256 is its own too.
//
// harness = false: main() prints one line per case and exits nonzero if any
// expectation does not hold.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use gherkin_cargo_test::{decode_feature, lint_feature, parse_feature, LintRule, LintSeverity};

#[path = "evidence/evidence.rs"]
mod evidence;

use evidence::Command;

const CHILD_VAR: &str = "GCT_INVISIBLE_CHARACTERS_CHILD";
const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/invisible-characters"
);

// --- SHA-256 (FIPS 180-4), for the check that the copy is kept equal ----------------

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, b) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

// --- The tables ------------------------------------------------------------------

/// A JSON string as the tables write it (RFC 8259: `\b \f \n \r \t \" \\ \/`
/// and `\uXXXX`, an astral character as a surrogate pair).
fn json_string(s: &str) -> String {
    let inner = s
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or_else(|| panic!("not a JSON string: {s:?}"));
    let mut units: Vec<u16> = Vec::new();
    let mut chars = inner.chars();
    let push = |c: char, units: &mut Vec<u16>| {
        let mut b = [0u16; 2];
        units.extend_from_slice(c.encode_utf16(&mut b));
    };
    while let Some(c) = chars.next() {
        if c != '\\' {
            push(c, &mut units);
            continue;
        }
        match chars.next().expect("an escape") {
            'b' => units.push(8),
            'f' => units.push(12),
            'n' => units.push(10),
            'r' => units.push(13),
            't' => units.push(9),
            '"' => units.push(34),
            '\\' => units.push(92),
            '/' => units.push(47),
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                units.push(u16::from_str_radix(&hex, 16).expect("four hex digits"));
            }
            other => panic!("unknown escape \\{other}"),
        }
    }
    String::from_utf16(&units).expect("well-formed UTF-16 in a JSON string")
}

fn table(name: &str) -> Vec<Vec<String>> {
    let text = fs::read_to_string(Path::new(DIR).join(name)).expect("read a table");
    text.split('\n')
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

struct Refused {
    code: u32,
    place: String,
    text: String,
    line: usize,
    column: usize,
    message: String,
}

fn refused_rows() -> Vec<Refused> {
    table("refused.tsv")
        .into_iter()
        .map(|r| {
            assert_eq!(r.len(), 6, "a refused.tsv row has six columns: {r:?}");
            Refused {
                code: u32::from_str_radix(r[0].strip_prefix("U+").expect("U+"), 16).expect("hex"),
                place: r[1].clone(),
                text: json_string(&r[2]),
                line: r[3].parse().expect("line"),
                column: r[4].parse().expect("column"),
                message: r[5].clone(),
            }
        })
        .collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex byte"))
        .collect()
}

/// `file:line: error[invisible-character]: ` is the frame; the lint drops it.
fn frame_of(file: &str, line: usize) -> String {
    format!("{file}:{line}: error[invisible-character]: ")
}

// --- Cases -------------------------------------------------------------------------

type Case = fn() -> Result<String, String>;

fn tables_are_the_vendored_copies() -> Result<String, String> {
    let sums =
        fs::read_to_string(Path::new(DIR).join("tables.sha256")).map_err(|e| e.to_string())?;
    let mut checked = 0;
    for line in sums.lines() {
        let (sum, name) = line.split_once("  ").ok_or("a line of tables.sha256")?;
        let bytes = fs::read(Path::new(DIR).join(name)).map_err(|e| format!("{name}: {e}"))?;
        if sha256_hex(&bytes) != sum {
            return Err(format!("{name} is not the copy tables.sha256 records"));
        }
        checked += 1;
    }
    if checked != 4 {
        return Err(format!("tables.sha256 names {checked} files, not 4"));
    }
    // The reader's own check: the SHA-256 of "abc".
    if sha256_hex(b"abc") != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" {
        return Err("the SHA-256 of this file is wrong".into());
    }
    Ok("4 tables equal their recorded sums".into())
}

fn every_refused_row_through_the_parser_and_the_linter() -> Result<String, String> {
    let rows = refused_rows();
    for r in &rows {
        let what = format!("{} {} line {} column {}", r.code, r.place, r.line, r.column);
        let e = match parse_feature(&r.text, "counter.feature") {
            Ok(_) => return Err(format!("{what}: the parser read the file")),
            Err(e) => e,
        };
        if e.to_string() != r.message || e.rule != "invisible-character" || e.line != r.line {
            return Err(format!("{what}: the parser said\n{e}\nnot\n{}", r.message));
        }
        let findings = lint_feature(&r.text, "counter.feature");
        let expected = r.message.strip_prefix(&frame_of("counter.feature", r.line));
        let expected = expected.ok_or_else(|| format!("{what}: the table's frame"))?;
        let ok = findings.len() == 1
            && findings[0].rule == LintRule::InvisibleCharacter
            && findings[0].severity == LintSeverity::Error
            && findings[0].line == r.line
            && findings[0].message == expected;
        if !ok {
            return Err(format!("{what}: the linter said {findings:?}"));
        }
    }
    Ok(format!(
        "{} rows: parser and linter give the table's message",
        rows.len()
    ))
}

fn the_table_holds_236_characters_and_every_name_is_the_listed_one() -> Result<String, String> {
    let rows = refused_rows();
    let codes: BTreeSet<u32> = rows.iter().map(|r| r.code).collect();
    if codes.len() != 236 {
        return Err(format!(
            "refused.tsv covers {} characters, not 236",
            codes.len()
        ));
    }
    // gct's own table holds each of those 236: the scan refuses every one.
    for code in &codes {
        // No line feed after it: a carriage return is refused only then.
        let text = format!(
            "Feature: Counter\n{}",
            char::from_u32(*code).expect("a char")
        );
        let e = parse_feature(&text, "counter.feature")
            .err()
            .ok_or(format!("U+{code:04X} is accepted by gct"))?;
        if !e.to_string().contains("error[invisible-character]") {
            return Err(format!("U+{code:04X}: the message is\n{e}"));
        }
    }
    // Each name of names.tsv is the one the message prints for that number.
    let names = table("names.tsv");
    for r in &names {
        let code = u32::from_str_radix(r[0].strip_prefix("U+").expect("U+"), 16).expect("hex");
        let text = format!(
            "Feature: Counter\n{}\n",
            char::from_u32(code).expect("a char")
        );
        let e = parse_feature(&text, "counter.feature")
            .err()
            .ok_or("accepted")?;
        let said = format!("holds {} {}, ", r[0], r[1]);
        if !e.to_string().contains(&said) {
            return Err(format!("{}: the message is\n{e}", r[0]));
        }
    }
    Ok(format!(
        "236 characters; {} listed names agree",
        names.len()
    ))
}

/// Every character that is not on the table is read, at the end of the title
/// line and at the end of a step line (so a trim by a Unicode property would
/// show); every one that is on it is refused. All of Unicode.
fn every_other_character_is_read_and_none_is_refused_by_a_property() -> Result<String, String> {
    let refused: BTreeSet<u32> = refused_rows().iter().map(|r| r.code).collect();
    let mut accepted = 0u32;
    for code in 0..=0x10FFFFu32 {
        let Some(ch) = char::from_u32(code) else {
            continue;
        };
        // The line feed ends a line, the carriage return is judged by what
        // follows it (the table's own cases, and below); the space and the
        // tab are the blanks the contract trims.
        if matches!(code, 0x09 | 0x0A | 0x0D | 0x20) {
            continue;
        }
        let text = format!("Feature: C{ch}\n  Scenario: S\n    Given x{ch}\n");
        let got = parse_feature(&text, "counter.feature");
        if refused.contains(&code) {
            let e = got.err().ok_or_else(|| format!("U+{code:04X} was read"))?;
            if e.rule != "invisible-character" {
                return Err(format!("U+{code:04X}: rule {}", e.rule));
            }
        } else {
            let p = got.map_err(|e| format!("U+{code:04X} was refused: {e}"))?;
            if p.feature != format!("C{ch}") || p.scenarios[0].steps[0].text != format!("x{ch}") {
                return Err(format!("U+{code:04X} was trimmed or changed"));
            }
            accepted += 1;
        }
    }
    // The carriage return: before a line feed it is the line break (a CRLF
    // file reads the same); anywhere else it is refused.
    let crlf = parse_feature(
        "Feature: C\r\n  Scenario: S\r\n    Given x\r\n",
        "c.feature",
    )
    .map_err(|e| e.to_string())?;
    if crlf.feature != "C" || crlf.scenarios[0].steps[0].text != "x" {
        return Err("a CRLF file does not read as an LF file".into());
    }
    Ok(format!(
        "{accepted} characters read, {} refused",
        refused.len()
    ))
}

fn every_accepted_row_is_read() -> Result<String, String> {
    let rows = table("accepted.tsv");
    for r in &rows {
        assert_eq!(r.len(), 5, "an accepted.tsv row has five columns: {r:?}");
        let (text, feature, scenario, step) = (
            json_string(&r[1]),
            json_string(&r[2]),
            json_string(&r[3]),
            json_string(&r[4]),
        );
        let p = parse_feature(&text, "counter.feature").map_err(|e| format!("{}: {e}", r[0]))?;
        let got = (
            p.feature.as_str(),
            p.scenarios[0].name.as_str(),
            p.scenarios[0].steps[0].text.as_str(),
        );
        if got != (feature.as_str(), scenario.as_str(), step.as_str()) {
            return Err(format!("{}: read {got:?}", r[0]));
        }
        let errors: Vec<_> = lint_feature(&text, "counter.feature")
            .into_iter()
            .filter(|f| f.severity == LintSeverity::Error)
            .collect();
        if !errors.is_empty() {
            return Err(format!("{}: the linter says {errors:?}", r[0]));
        }
    }
    Ok(format!(
        "{} rows read with their titles and step text",
        rows.len()
    ))
}

fn every_not_utf8_row_is_refused_in_the_same_words() -> Result<String, String> {
    let rows = table("not-utf8.tsv");
    for r in &rows {
        assert_eq!(r.len(), 5, "a not-utf8.tsv row has five columns: {r:?}");
        let bytes = unhex(&r[1]);
        let e = decode_feature(&bytes, "counter.feature")
            .err()
            .ok_or_else(|| format!("{}: the bytes were read", r[0]))?;
        let want_line: usize = r[2].parse().expect("line");
        if e.to_string() != r[4] || e.rule != "not-utf8" || e.line != want_line {
            return Err(format!("{}: said\n{e}\nnot\n{}", r[0], r[4]));
        }
        if !e
            .to_string()
            .contains(&format!("beginning with the byte {}", r[3]))
        {
            return Err(format!("{}: the byte {}", r[0], r[3]));
        }
    }
    // A valid file that holds the real character U+FFFD is read.
    let ok = "Feature: C\u{FFFD}\n  Scenario: S\n    Given x\n";
    decode_feature(ok.as_bytes(), "counter.feature").map_err(|e| e.to_string())?;
    let p = parse_feature(ok, "counter.feature").map_err(|e| e.to_string())?;
    if p.feature != "C\u{FFFD}" {
        return Err("U+FFFD was not kept".into());
    }
    Ok(format!("{} rows refused in the table's words", rows.len()))
}

// --- Through a child process: the runner's own door and the lint command ------------

static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn scratch(name: &str) -> PathBuf {
    let n = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("gct-invisible-{}-{n}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    evidence::folder(&dir);
    fs::create_dir_all(&dir).expect("create the scratch folder");
    dir
}

/// The environment a child that is read for its output gets: nothing that
/// changes it is inherited.
fn clean(cmd: &mut Command) {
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
            || k == CHILD_VAR
        {
            cmd.env_remove(k.as_ref());
        }
    }
}

/// Child mode: run every `*.feature` of the working directory as a test target
/// would, with a catch-all step that prints what it is given.
fn child_mode() {
    if std::env::var_os(CHILD_VAR).is_none() {
        return;
    }
    let mut stems: Vec<String> = fs::read_dir(".")
        .expect("read the folder")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter_map(|n| n.strip_suffix(".feature").map(str::to_string))
        .collect();
    stems.sort();
    let mut features = gherkin_cargo_test::Features::new(".");
    // Only `run()` places a manifest: the unsupervised seam asks for none.
    if std::env::var_os("GCT_INVISIBLE_CHARACTERS_TWO").is_none()
        && std::env::var_os("GCT_INVISIBLE_CHARACTERS_REPORT").is_none()
    {
        features = features.manifest("../manifest.ndjson");
    }
    for stem in stems {
        let name = stem.clone();
        features = features.feature(
            &stem,
            move |reg: &mut gherkin_cargo_test::StepRegistry<()>| {
                let name = name.clone();
                reg.define(r"^(.*)$", move |_, a, _| {
                    println!("RAN\t{name}\t{}", a[0]);
                    assert!(!a[0].contains("must fail"), "the step must fail");
                });
            },
        );
    }
    if std::env::var_os("GCT_INVISIBLE_CHARACTERS_TWO").is_some() {
        // Two `Features` in one process (second-read finding 2.1): the first
        // is read under a selection that leaves out the refused file's
        // check trial, so nobody has printed the refusal when the second
        // one is built.
        // With the value "ran" the first call runs the refused file's trial
        // too: libtest has printed the text, so nothing may print it again.
        let ran = std::env::var_os("GCT_INVISIBLE_CHARACTERS_TWO").is_some_and(|v| v == "ran");
        let args = libtest_mimic::Arguments {
            filter: if ran { None } else { Some("Other one".into()) },
            ..libtest_mimic::Arguments::default()
        };
        let _ = features.__unsupervised_run_with(&args);
        gherkin_cargo_test::Features::new("../g")
            .feature("clean", |reg: &mut gherkin_cargo_test::StepRegistry<()>| {
                reg.define(r"^(.*)$", |_, _, _| {});
            })
            .run()
    }
    if std::env::var_os("GCT_INVISIBLE_CHARACTERS_REPORT").is_some() {
        // `__unsupervised_run_with` called directly: print what the report says and end
        // with exit 0 whatever it holds, so the parent reads the report and
        // not an exit code (a refusal on record must not stay in a process
        // that other tests share, so this runs in a child).
        let args = libtest_mimic::Arguments::from_iter(std::env::args());
        let report = features.__unsupervised_run_with(&args);
        println!(
            "REPORT\t{}\t{}",
            report.conclusion.num_failed,
            report
                .refusal
                .as_deref()
                .map_or("-".to_string(), |r| r.replace('\n', "\\n"))
        );
        exit(0);
    }
    features.run()
}

struct Child {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Run the files of `dir` through the runner's door; `../manifest.ndjson`
/// holds an older manifest the run must leave alone when it is refused.
fn run_door(dir: &Path) -> Child {
    run_door_with(dir, &[])
}

fn run_door_with(dir: &Path, extra: &[&str]) -> Child {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    clean(&mut cmd);
    let out = cmd
        .current_dir(dir)
        .env(CHILD_VAR, "1")
        .args(["--test-threads", "1"])
        .args(extra)
        .output()
        .expect("spawn the child");
    Child {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The failure text libtest-mimic prints for the trial `name`.
fn failure_of(out: &str, name: &str) -> Option<String> {
    let head = format!("---- {name} ----\n");
    let at = out.find(&head)? + head.len();
    let rest = &out[at..];
    // The block ends where libtest-mimic starts the next one or the closing
    // list, not at the first blank line: a blank line inside the text is
    // part of it (second-read finding 6.2).
    let end = ["\n\n---- ", "\n\n\nfailures:"]
        .iter()
        .filter_map(|m| rest.find(m))
        .min()
        .unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

const OLDER: &str = "older manifest\n";

fn door_dir(name: &str) -> (PathBuf, PathBuf) {
    let root = scratch(name);
    let dir = root.join("f");
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(root.join("manifest.ndjson"), OLDER).expect("older manifest");
    (root, dir)
}

fn every_refused_row_through_the_runners_door() -> Result<String, String> {
    let rows = refused_rows();
    let (root, dir) = door_dir("refused");
    for (i, r) in rows.iter().enumerate() {
        fs::write(dir.join(format!("r{i:04}.feature")), r.text.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    // A file that is fine runs too, beside all of them (item 5: the other
    // files' scenarios still run).
    fs::write(
        dir.join("zz-fine.feature"),
        "Feature: Fine\n  Scenario: Fine one\n    Given the fine step\n",
    )
    .map_err(|e| e.to_string())?;
    let c = run_door(&dir);
    for (i, r) in rows.iter().enumerate() {
        let got = failure_of(&c.stdout, &format!("r{i:04} :: parses")).ok_or_else(|| {
            format!(
                "row {i}: no failing check trial in\n{}",
                &c.stdout[..c.stdout.len().min(600)]
            )
        })?;
        let want = r
            .message
            .replacen("counter.feature", &format!("r{i:04}.feature"), 1);
        if got != want {
            return Err(format!(
                "row {i} ({} {}): the runner said\n{got}\nnot\n{want}",
                r.code, r.place
            ));
        }
    }
    if c.code != Some(101) {
        return Err(format!("exit {:?}, not 101", c.code));
    }
    if !c.stdout.contains("RAN\tzz-fine\tthe fine step") {
        return Err("the fine file's scenario did not run".into());
    }
    if c.stdout.matches("RAN\t").count() != 1 {
        return Err("a scenario of a refused file ran".into());
    }
    if fs::read_to_string(root.join("manifest.ndjson")).map_err(|e| e.to_string())? != OLDER {
        return Err("the older manifest was touched".into());
    }
    let _ = fs::remove_dir_all(&root);
    Ok(format!(
        "{} rows refused through the door, whole message equal",
        rows.len()
    ))
}

fn every_not_utf8_row_through_the_runners_door() -> Result<String, String> {
    let rows = table("not-utf8.tsv");
    let (root, dir) = door_dir("not-utf8");
    for (i, r) in rows.iter().enumerate() {
        fs::write(dir.join(format!("u{i:02}.feature")), unhex(&r[1])).map_err(|e| e.to_string())?;
    }
    let c = run_door(&dir);
    for (i, r) in rows.iter().enumerate() {
        let got = failure_of(&c.stdout, &format!("u{i:02} :: parses"))
            .ok_or_else(|| format!("row {i}: no failing check trial"))?;
        let want = r[4].replacen("counter.feature", &format!("u{i:02}.feature"), 1);
        if got != want {
            return Err(format!(
                "row {i} ({}): the runner said\n{got}\nnot\n{want}",
                r[0]
            ));
        }
    }
    if c.code != Some(101) || c.stdout.contains("RAN\t") {
        return Err(format!("exit {:?}; a scenario ran", c.code));
    }
    if fs::read_to_string(root.join("manifest.ndjson")).map_err(|e| e.to_string())? != OLDER {
        return Err("the older manifest was touched".into());
    }
    let _ = fs::remove_dir_all(&root);
    Ok(format!("{} rows refused through the door", rows.len()))
}

fn every_accepted_row_through_the_runners_door() -> Result<String, String> {
    let rows = table("accepted.tsv");
    let (root, dir) = door_dir("accepted");
    // Two files of one folder may not declare one feature name (unit D): the
    // rows go into as many folders as the most repeated feature name needs,
    // each row into the first folder that has no file of its feature name yet.
    let mut folders: Vec<(PathBuf, BTreeSet<String>)> = Vec::new();
    let mut folder_of: Vec<usize> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let at = match folders.iter().position(|(_, names)| !names.contains(&r[2])) {
            Some(at) => at,
            None => {
                let d = if folders.is_empty() {
                    dir.clone()
                } else {
                    root.join(format!("f{}", folders.len()))
                };
                fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                folders.push((d, BTreeSet::new()));
                folders.len() - 1
            }
        };
        folders[at].1.insert(r[2].clone());
        folder_of.push(at);
        fs::write(
            folders[at].0.join(format!("a{i:04}.feature")),
            json_string(&r[1]),
        )
        .map_err(|e| e.to_string())?;
    }
    let mut children = Vec::new();
    for (d, _) in &folders {
        let c = run_door(d);
        if c.code != Some(0) {
            return Err(format!("exit {:?}:\n{}{}", c.code, c.stdout, c.stderr));
        }
        children.push(c);
    }
    for (i, r) in rows.iter().enumerate() {
        let c = &children[folder_of[i]];
        let mut ran: BTreeMap<String, String> = BTreeMap::new();
        // The step prints inside libtest-mimic's "test <name> ... " line.
        for l in c
            .stdout
            .lines()
            .filter_map(|l| l.split_once("RAN\t").map(|p| p.1))
        {
            let (stem, step) = l.split_once('\t').ok_or("a RAN line")?;
            ran.insert(stem.to_string(), step.to_string());
        }
        let want = json_string(&r[4]);
        if ran.get(&format!("a{i:04}")) != Some(&want) {
            return Err(format!(
                "row {i} ({}): the step read was {:?}",
                r[0],
                ran.get(&format!("a{i:04}"))
            ));
        }
        // The title is the one on the very line that file's step printed
        // on, compared whole (second-read finding 6.3: many rows share one
        // title, so a search of the output could not tell them apart).
        let title = format!("{} :: {}", json_string(&r[2]), json_string(&r[3]));
        let stem = format!("a{i:04}");
        let on_line = c
            .stdout
            .lines()
            .find(|l| l.contains(&format!("RAN\t{stem}\t")))
            .and_then(|l| l.split_once(" ... "))
            .map(|(head, _)| head.trim_end())
            .and_then(|head| {
                head.strip_prefix("test ")
                    .or(head.split_once("] ").map(|p| p.1))
            });
        if on_line != Some(title.as_str()) {
            return Err(format!(
                "row {i} ({}): the test of its step is named {on_line:?}, not {title:?}",
                r[0]
            ));
        }
    }
    let _ = fs::remove_dir_all(&root);
    Ok(format!(
        "{} rows read through the door, in {} folders",
        rows.len(),
        folders.len()
    ))
}

/// A selection (a name filter, `--skip`, `--exact`, `--list`) does not make
/// the refusal vanish: the run is red and says why, whether or not the file's
/// failing check trial was in the selection.
fn a_selection_does_not_hide_the_refusal() -> Result<String, String> {
    let (root, dir) = door_dir("selection");
    fs::write(
        dir.join("counter.feature"),
        "Feature: C\n  Scenario: S\n    Given a\u{200B}b\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        dir.join("other.feature"),
        "Feature: Other\n  Scenario: Other one\n    Given the other\n",
    )
    .map_err(|e| e.to_string())?;
    let said =
        "counter.feature:3: error[invisible-character]: column 12 holds U+200B ZERO WIDTH SPACE, ";
    let mut seen = 0;
    for extra in [
        vec!["Other one"],
        vec!["--skip", "parses"],
        vec!["--exact", "Other :: Other one"],
        vec!["--list"],
        vec!["parses"],
    ] {
        let c = run_door_with(&dir, &extra);
        let all = format!("{}{}", c.stdout, c.stderr);
        if c.code != Some(101) || !all.contains(said) {
            return Err(format!("{extra:?}: exit {:?}, output:\n{all}", c.code));
        }
        // Said once, not twice (the failing trial's own text, or the one
        // line `run` prints when that trial was not selected); and a line
        // the runner prints on its own starts with its prefix (A1).
        let times = all.matches(said).count();
        if times != 1 {
            return Err(format!("{extra:?}: the refusal said {times} times:\n{all}"));
        }
        let prefixed = format!("gherkin-cargo-test: {said}");
        if extra != ["parses"] && !c.stderr.contains(&prefixed) {
            return Err(format!("{extra:?}: no prefixed line on stderr:\n{all}"));
        }
        seen += 1;
    }
    if fs::read_to_string(root.join("manifest.ndjson")).map_err(|e| e.to_string())? != OLDER {
        return Err("the older manifest was touched".into());
    }
    let _ = fs::remove_dir_all(&root);
    Ok(format!("{seen} selections: red, and the refusal said"))
}

// --- Every entry point says a refusal whose check trial did not run -----------

const COUNTER_REFUSED: &str = "Feature: C\n  Scenario: S\n    Given a\u{200B}b\n";
const COUNTER_SAID: &str = "counter.feature:3: error[invisible-character]";
const COUNTER2_SAID: &str = "counter2.feature:3: error[invisible-character]";
const PREFIX: &str = "gherkin-cargo-test: ";
const OTHER: &str = "Feature: Other\n  Scenario: Other one\n    Given the other\n";
const BAD: &str = "Feature: Bad\n  Scenario: Bad one\n    Given this must fail\n";

/// The folder of one case: the files, an older manifest beside it.
fn folder_of(name: &str, files: &[(&str, &str)]) -> Result<(PathBuf, PathBuf), String> {
    let (root, dir) = door_dir(name);
    for (file, text) in files {
        fs::write(dir.join(file), text).map_err(|e| e.to_string())?;
    }
    Ok((root, dir))
}

fn run_report(dir: &Path, extra: &[&str]) -> Child {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    clean(&mut cmd);
    let out = cmd
        .current_dir(dir)
        .env(CHILD_VAR, "1")
        .env("GCT_INVISIBLE_CHARACTERS_REPORT", "1")
        .args(["--test-threads", "1"])
        .args(extra)
        .output()
        .expect("spawn the child");
    Child {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// How often a refusal's text is printed: (stdout, stderr, stderr with the
/// runner's prefix).
fn times(c: &Child, said: &str) -> (usize, usize, usize) {
    (
        c.stdout.matches(said).count(),
        c.stderr.matches(said).count(),
        c.stderr.matches(&format!("{PREFIX}{said}")).count(),
    )
}

/// One row of the table: a folder, a selection, and what `run` must print.
struct Row {
    folder: &'static str,
    extra: &'static [&'static str],
    // (the text, on stdout, on stderr): each with the prefix, once or never.
    said: &'static [(&'static str, usize, usize)],
    // The text that must come first on stderr, when two are said.
    stderr_order: Option<(&'static str, &'static str)>,
}

fn folder_files(folder: &str) -> Vec<(&'static str, &'static str)> {
    match folder {
        // One refused file beside one good file.
        "P" => vec![
            ("counter.feature", COUNTER_REFUSED),
            ("other.feature", OTHER),
        ],
        // And a good scenario that fails when it runs.
        "Q" => vec![
            ("counter.feature", COUNTER_REFUSED),
            ("other.feature", OTHER),
            ("bad.feature", BAD),
        ],
        // Two refused files beside a good one.
        "R" => vec![
            ("counter.feature", COUNTER_REFUSED),
            (
                "counter2.feature",
                "Feature: C2\n  Scenario: S\n    Given a\u{200B}b\n",
            ),
            ("other.feature", OTHER),
        ],
        // A refused file whose feature name is a good file's.
        "S" => vec![
            (
                "counter.feature",
                "Feature: Other\n  Scenario: S\n    Given a\u{200B}b\n",
            ),
            ("other.feature", OTHER),
        ],
        // A refused file beside two good files whose names collide.
        "T" => vec![
            ("counter.feature", COUNTER_REFUSED),
            ("other.feature", OTHER),
            ("other2.feature", OTHER),
        ],
        _ => unreachable!(),
    }
}

fn the_refusal_is_said_once_under_every_selection() -> Result<String, String> {
    let rows = [
        // A failing check trial of the file: libtest prints the text.
        Row {
            folder: "P",
            extra: &[],
            said: &[(COUNTER_SAID, 1, 0)],
            stderr_order: None,
        },
        Row {
            folder: "P",
            extra: &["parses"],
            said: &[(COUNTER_SAID, 1, 0)],
            stderr_order: None,
        },
        // Selections that leave the check trial out: one prefixed line.
        Row {
            folder: "P",
            extra: &["Other one"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
        Row {
            folder: "P",
            extra: &["--skip", "parses"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
        Row {
            folder: "P",
            extra: &["--exact", "Other :: Other one"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
        Row {
            folder: "P",
            extra: &["--ignored"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
        Row {
            folder: "P",
            extra: &["--list"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
        // Item 2: a good scenario FAILS while the file's trial is left out.
        Row {
            folder: "Q",
            extra: &["Bad one"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
        // The trial ran and failed, another scenario failed too: said once.
        Row {
            folder: "Q",
            extra: &[],
            said: &[(COUNTER_SAID, 1, 0)],
            stderr_order: None,
        },
        // Two refused files, neither trial run: both, in file order.
        Row {
            folder: "R",
            extra: &["Other one"],
            said: &[(COUNTER_SAID, 0, 1), (COUNTER2_SAID, 0, 1)],
            stderr_order: Some((COUNTER_SAID, COUNTER2_SAID)),
        },
        // Two refused files, one trial run: the other is said on stderr.
        Row {
            folder: "R",
            extra: &["counter2 :: parses"],
            said: &[(COUNTER_SAID, 0, 1), (COUNTER2_SAID, 1, 0)],
            stderr_order: None,
        },
        Row {
            folder: "R",
            extra: &[],
            said: &[(COUNTER_SAID, 1, 0), (COUNTER2_SAID, 1, 0)],
            stderr_order: None,
        },
        // A refused file that shares its feature name with a good file is
        // left out of the name check: no collision, one refusal.
        Row {
            folder: "S",
            extra: &[],
            said: &[(COUNTER_SAID, 1, 0)],
            stderr_order: None,
        },
        Row {
            folder: "S",
            extra: &["Other one"],
            said: &[(COUNTER_SAID, 0, 1)],
            stderr_order: None,
        },
    ];
    let mut seen = 0;
    for (n, row) in rows.iter().enumerate() {
        let (root, dir) = folder_of(&format!("said{n}"), &folder_files(row.folder))?;
        let c = run_door_with(&dir, row.extra);
        let label = format!("folder {} {:?}", row.folder, row.extra);
        let all = format!("{}{}", c.stdout, c.stderr);
        if c.code != Some(101) {
            return Err(format!("{label}: exit {:?}\n{all}", c.code));
        }
        for (said, on_out, on_err) in row.said {
            let got = times(&c, said);
            if got != (*on_out, *on_err, *on_err) {
                return Err(format!(
                    "{label}: {said}: (stdout, stderr, prefixed stderr) {got:?}, wanted {:?}\n{all}",
                    (on_out, on_err, on_err)
                ));
            }
        }
        if let Some((first, second)) = row.stderr_order {
            let (a, b) = (c.stderr.find(first), c.stderr.find(second));
            if a.is_none() || b.is_none() || a > b {
                return Err(format!("{label}: not in file order:\n{}", c.stderr));
            }
        }
        // The good scenario is not run by a refused folder's other files.
        if row.folder == "S" && row.extra.is_empty() && !c.stdout.contains("RAN\tother\t") {
            return Err(format!("{label}: the good file did not run:\n{all}"));
        }
        if fs::read_to_string(root.join("manifest.ndjson")).map_err(|e| e.to_string())? != OLDER {
            return Err(format!("{label}: the older manifest was touched"));
        }
        let _ = fs::remove_dir_all(&root);
        seen += 1;
    }
    // A refused file in a folder where two good files collide: the folder's
    // refusal is the one trial built (unit D), the file's own refusal is not
    // reached; red, the collision said once, no scenario run.
    let (root, dir) = folder_of("said-t", &folder_files("T"))?;
    let c = run_door_with(&dir, &[]);
    let all = format!("{}{}", c.stdout, c.stderr);
    if c.code != Some(101)
        || all.matches("error[duplicate-feature-name]").count() != 1
        || all.contains("RAN\t")
    {
        return Err(format!("folder T: exit {:?}\n{all}", c.code));
    }
    let _ = fs::remove_dir_all(&root);
    Ok(format!(
        "{} selections and folders: red, each text said once",
        seen + 1
    ))
}

/// `Features::__unsupervised_run_with` called directly carries the refusal in its report,
/// the check trial of the file not having run in that call.
fn run_with_carries_the_refusal() -> Result<String, String> {
    // (folder, selection, num_failed, the texts the report holds in order)
    let rows: [(&str, &[&str], usize, &[&str]); 14] = [
        ("P", &[], 1, &[]),
        ("P", &["parses"], 1, &[]),
        ("P", &["Other one"], 0, &[COUNTER_SAID]),
        ("P", &["--skip", "parses"], 0, &[COUNTER_SAID]),
        ("P", &["--exact", "Other :: Other one"], 0, &[COUNTER_SAID]),
        ("P", &["--ignored"], 0, &[COUNTER_SAID]),
        ("P", &["--list"], 0, &[COUNTER_SAID]),
        ("Q", &["Bad one"], 1, &[COUNTER_SAID]),
        ("R", &["Other one"], 0, &[COUNTER_SAID, COUNTER2_SAID]),
        ("R", &["counter2 :: parses"], 1, &[COUNTER_SAID]),
        ("R", &[], 2, &[]),
        ("S", &["Other one"], 0, &[COUNTER_SAID]),
        // The filter guard fires (no scenario runs) AND a file refusal is
        // unshown: the file's text is the report's, not the guard's.
        ("P", &["nomatch"], 0, &[COUNTER_SAID]),
        (
            "P",
            &["--skip", "parses", "--skip", "other"],
            0,
            &[COUNTER_SAID],
        ),
    ];
    let mut seen = 0;
    for (n, (folder, extra, failed, texts)) in rows.iter().enumerate() {
        let (root, dir) = folder_of(&format!("report{n}"), &folder_files(folder))?;
        let c = run_report(&dir, extra);
        let label = format!("run_with, folder {folder} {extra:?}");
        let report = c
            .stdout
            .lines()
            .find_map(|l| l.strip_prefix("REPORT\t"))
            .ok_or_else(|| format!("{label}: no report:\n{}{}", c.stdout, c.stderr))?;
        let (got_failed, got_refusal) = report.split_once('\t').ok_or("a report")?;
        if got_failed != failed.to_string() {
            return Err(format!("{label}: num_failed {got_failed}, wanted {failed}"));
        }
        let wanted: Vec<String> = texts.iter().map(|t| format!("{PREFIX}{t}")).collect();
        let held: Vec<&str> = if got_refusal == "-" {
            Vec::new()
        } else {
            got_refusal.split("\\n").collect()
        };
        if held.len() != wanted.len()
            || held
                .iter()
                .zip(&wanted)
                .any(|(h, w)| !h.starts_with(w.as_str()))
        {
            return Err(format!(
                "{label}: the report holds {held:?}, wanted {wanted:?}"
            ));
        }
        // The report carries it; the call prints nothing of its own beyond
        // the one line of every unsupervised call and libtest's own text (a
        // prefixed line with the refusal would say it twice).
        let line = format!("{PREFIX}__unsupervised_run_with was called: this part of the run is not supervised. Nothing judges how it ends, and it places no manifest. Only run() gives a verdict.\n");
        if c.stderr.matches(&line).count() != 1 || c.stderr.replace(&line, "").contains(PREFIX) {
            return Err(format!(
                "{label}: the call printed other lines than its own one:\n{}",
                c.stderr
            ));
        }
        let _ = fs::remove_dir_all(&root);
        seen += 1;
    }
    Ok(format!(
        "{seen} selections: the report holds the refusal or nothing, as said"
    ))
}

/// A second `Features` in one process after a file refusal that nobody has
/// printed yet does not end the process silently.
fn a_second_features_does_not_end_silently() -> Result<String, String> {
    let a = second_features("two", "1", 0, 1)?;
    let b = second_features("two-ran", "ran", 1, 0)?;
    Ok(format!("{a}; {b}"))
}

/// A second `Features` after a first call: the refusal is said once, on
/// stdout when the first call ran its trial, else on stderr (prefixed).
fn second_features(name: &str, mode: &str, on_out: usize, on_err: usize) -> Result<String, String> {
    let (root, dir) = door_dir(name);
    fs::write(
        dir.join("counter.feature"),
        "Feature: C\n  Scenario: S\n    Given a\u{200B}b\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        dir.join("other.feature"),
        "Feature: Other\n  Scenario: Other one\n    Given the other\n",
    )
    .map_err(|e| e.to_string())?;
    let clean_dir = root.join("g");
    fs::create_dir_all(&clean_dir).map_err(|e| e.to_string())?;
    fs::write(
        clean_dir.join("clean.feature"),
        "Feature: Clean\n  Scenario: Clean one\n    Given the clean step\n",
    )
    .map_err(|e| e.to_string())?;
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    clean(&mut cmd);
    let out = cmd
        .current_dir(&dir)
        .env(CHILD_VAR, "1")
        .env("GCT_INVISIBLE_CHARACTERS_TWO", mode)
        .output()
        .map_err(|e| e.to_string())?;
    let c = Child {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    };
    let all = format!("{}{}", c.stdout, c.stderr);
    if c.code != Some(101) || times(&c, COUNTER_SAID) != (on_out, on_err, on_err) {
        return Err(format!("exit {:?}, output:\n{all}", c.code));
    }
    let _ = fs::remove_dir_all(&root);
    Ok("the refusal is said once, the run is red".into())
}

fn the_lint_command_agrees() -> Result<String, String> {
    let bin = env!("CARGO_BIN_EXE_gct-lint");
    let dir = scratch("lint");
    let mut checked = 0;
    let run = |file: &Path| {
        let mut cmd = Command::new(bin);
        clean(&mut cmd);
        let out = cmd
            .current_dir(&dir)
            .arg(file.file_name().unwrap())
            .output()
            .expect("run gct-lint");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    for (i, r) in table("not-utf8.tsv").iter().enumerate() {
        let f = dir.join(format!("counter{i}.feature"));
        fs::write(&f, unhex(&r[1])).map_err(|e| e.to_string())?;
        let (code, out) = run(&f);
        let want = format!(
            "{}\n",
            r[4].replacen("counter.feature", &format!("counter{i}.feature"), 1)
        );
        if code != Some(1) || out != want {
            return Err(format!(
                "not-utf8 row {i}: exit {code:?}, said\n{out}not\n{want}"
            ));
        }
        checked += 1;
    }
    for (i, r) in refused_rows()
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 37 == 0)
    {
        let f = dir.join(format!("counter{i}.feature"));
        fs::write(&f, r.text.as_bytes()).map_err(|e| e.to_string())?;
        let (code, out) = run(&f);
        let want = format!(
            "{}\n",
            r.message
                .replacen("counter.feature", &format!("counter{i}.feature"), 1)
        );
        if code != Some(1) || out != want {
            return Err(format!(
                "refused row {i}: exit {code:?}, said\n{out}not\n{want}"
            ));
        }
        checked += 1;
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(format!("{checked} rows through gct-lint"))
}

fn main() {
    child_mode();
    evidence::on_panic();
    let cases: [(&str, Case); 14] = [
        (
            "the tables are the vendored copies",
            tables_are_the_vendored_copies,
        ),
        (
            "236 characters, names agree",
            the_table_holds_236_characters_and_every_name_is_the_listed_one,
        ),
        (
            "refused rows: parser and linter",
            every_refused_row_through_the_parser_and_the_linter,
        ),
        (
            "every other character is read",
            every_other_character_is_read_and_none_is_refused_by_a_property,
        ),
        ("accepted rows are read", every_accepted_row_is_read),
        (
            "not-utf8 rows are refused",
            every_not_utf8_row_is_refused_in_the_same_words,
        ),
        (
            "refused rows through the door",
            every_refused_row_through_the_runners_door,
        ),
        (
            "not-utf8 rows through the door",
            every_not_utf8_row_through_the_runners_door,
        ),
        (
            "accepted rows through the door",
            every_accepted_row_through_the_runners_door,
        ),
        (
            "a selection does not hide the refusal",
            a_selection_does_not_hide_the_refusal,
        ),
        (
            "a second Features does not end silently",
            a_second_features_does_not_end_silently,
        ),
        (
            "the refusal is said once under every selection",
            the_refusal_is_said_once_under_every_selection,
        ),
        ("run_with carries the refusal", run_with_carries_the_refusal),
        ("gct-lint agrees", the_lint_command_agrees),
    ];
    let mut failed = 0;
    for (name, case) in cases {
        evidence::begin();
        match case() {
            Ok(note) => println!("ok   {name}: {note}"),
            Err(e) => {
                failed += 1;
                println!("FAIL {name}: {e}{}", evidence::tell());
            }
        }
    }
    if failed > 0 {
        println!("{failed} case(s) failed");
        exit(1);
    }
    println!("all cases ok");
}
