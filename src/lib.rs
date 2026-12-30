//! gherkin-cargo-test
//! A tiny, honest Gherkin runner on top of `cargo test`, via libtest-mimic.
//!
//! This is the Rust sibling of gherkin-node-test (same author, same philosophy,
//! same grammar). It parses the practical core of Gherkin — Feature / Background /
//! Scenario / Scenario Outline + Examples, with Given·When·Then·And·But·* steps,
//! step-level data tables, and @skip/@todo tags — and turns each scenario into a
//! libtest-mimic Trial run under `cargo test`. Scenario Outlines are expanded
//! once per Examples row.
//!
//! The high-level entry point is the `Features` builder: it discovers every
//! *.feature in a directory, runs each against its OWN scoped registry with its
//! OWN typed World (step patterns and world state never leak between features),
//! and registers guard trials that fail on ambiguous steps, on unbound steps
//! (which would otherwise register as ignored — reported GREEN by the runner),
//! on definitions no scenario consumes (the wip ratchet's dual — deletion is
//! the remedy; a spec-first consumer scenario held in wip is the sanctioned
//! keep), and on definer keys that match no feature file. A feature still being
//! bootstrapped opts out of the unbound-step ratchet by name via `.wip(base)`.
//! `.manifest(path)` opts into the run manifest — a committed record of what
//! ran, one sorted `{file, title, status}` row per scenario (see
//! `ManifestRecorder`), byte-compatible with the node sibling's. It is written
//! beside its place as `<manifest>.pending` and moved in at the end of a
//! complete run; only `run()` places it.
//!
//! SUPPORTED grammar (the practical core, guarded loudly):
//!   Feature:            one per file, required
//!   Background:         optional, at most one, before any Scenario
//!   Scenario:           free text title
//!   Scenario Outline:   + exactly one Examples: table; `<placeholder>` substitution
//!   Examples:           a leading header row then >=1 data row, pipe-delimited
//!   Steps:              Given | When | Then | And | But | *   followed by text
//!   Step data tables:   | rows after a step attach to it; the step closure
//!                       receives a cucumber-compatible DataTable as its last
//!                       argument (raw/rows/hashes/rows_hash/transpose). Cells
//!                       honor \| \\ \n escapes; other backslashes are literal.
//!   Tags:               @skip marks the trial ignored (steps must still BIND —
//!                       skip means "don't run", never "don't bind"); @todo is
//!                       inverted (xfail): the scenario runs, an expected
//!                       failure is printed and gates nothing, and a @todo
//!                       that PASSES fails the run naming the stale tag
//!                       (trials keep the [todo] kind label — the node
//!                       sibling's runtimes have no marker for plain tests;
//!                       accepted asymmetry, ratified 2026-08-03); tags
//!                       on Feature: apply to all its scenarios; all other tags
//!                       (e.g. @AC3) are carried but have no effect. @only is
//!                       REJECTED loudly — use `cargo test <name filter>`.
//!                       `@needs:<name>` says the scenario needs something
//!                       of the host (`Features::need`): where the need's
//!                       check answers no, the scenario is not run, its trial
//!                       is ignored under the label `[unmet]`, and its
//!                       manifest status is `unmet`.
//!                       Combining @skip/@todo/@only on one scenario is a loud
//!                       parse error — runners disagree on which would win.
//!                       A line that begins with `@` holds only tags, each
//!                       with its own `@`: from the first word that begins
//!                       with `#` it is a comment, and a word with no `@`
//!                       before that is a parse error.
//!   Comments (# ...) and the Feature narrative are ignored.
//!
//! DELIBERATELY NOT SUPPORTED. Structural misuse is REJECTED LOUDLY — each
//! returns a GherkinSyntaxError with file:line:
//!   - doc strings (""" or ```)            - the Rule: keyword (Gherkin 6)
//!   - multiple Examples per Outline       - a step after its Examples table
//!   - a Scenario/Outline with no steps    - a table row with no preceding step
//!   - ragged table rows                   - a table row missing its closing |
//!   - a Feature with no scenarios (a header + narrative registers nothing and
//!     would read as a passing file)
//!   - tags before a Background:, an Examples:, a step or a table row, or at the
//!     end of the file
//!
//! Two non-features are NOT special-cased, by design (no dedicated error):
//!   - Cucumber Expressions ({int}, …): step text is matched by regex via
//!     StepRegistry — write a regex; there is no {int} expansion.
//!   - i18n: English keywords only. A line that begins with a non-English or
//!     wrong-case keyword is treated as narrative and dropped with no error;
//!     only a scenario left with no step is refused.
//!
//! If you need the real thing, reach for the `gherkin` crate or cucumber-rs.
//! See README.md for the full grammar and rationale.
//!
//! HONEST RUNS. A name filter or `--skip` under which no scenario ran fails
//! the run, exit status 101; the runner's own check trials do not count as a scenario
//! run. A failing step's failure names its role (Given, When or Then, with
//! And, But and `*` resolved) on a `role:` line and, when the failure came
//! from the `harness` module, its `cause:`; both are information only and
//! change no verdict. The `harness` module is one way to wait, with a machine
//! time factor read from `ABDD_TIME_SCALE`. See README.md for the detail.
//!
//! 0.13.0. `Features::run()` is supervised: the process cargo started runs
//! no scenario; it starts this binary again and that copy runs the trials, so
//! the code before `run()` in `main` runs twice. A copy that something ends
//! early is red (`early-exit`, `copy-stopped`). One process gives one verdict:
//! a second call of `run()` is refused (`second-run`). A refusal that 0.13.0 adds
//! prints `error[<name>]: <message>`, after its place where it has one, and the
//! name does not change: a pattern given to `define` that is not written in the
//! whole-sentence form (`^...$`), a feature file that holds a character a
//! reader cannot see or bytes that are not UTF-8, two feature files with one
//! feature name, two scenarios with one test name, and the faults of a host
//! need. Refusals older than 0.13.0 have no name and keep their words, but for
//! the end of one filter line. One that 0.13.0 adds has no name either: a word
//! on a tag line that is not a tag is a plain parse
//! error. The README lists every name, and every known limit.
//!
//! Two boring dependencies — `regex` (step matching) and `libtest-mimic`
//! (per-scenario Trials under `cargo test`). Zero-dependency is a non-goal here:
//! hand-rolling a regex engine or a test protocol would be its own foot-gun.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe, Location};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use libtest_mimic::{Arguments, Failed, Trial};
use regex::Regex;

mod characters;
pub mod harness;
mod names;
mod needs;
mod placing;
mod refusal;
#[cfg(feature = "unsupervised-test-seam")]
mod seam;
mod sha256;
mod supervise;

#[cfg(feature = "unsupervised-test-seam")]
#[doc(hidden)]
pub use report::RunReport;

// --- Error --------------------------------------------------------------------

/// Returned when a feature file uses syntax this parser does not support, or a
/// malformed construct it would otherwise mis-read. The message is prefixed
/// with `file:line:` and `.line` carries the 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GherkinSyntaxError {
    pub line: usize,
    /// Which lint rule this refusal surfaces as — the parser's refusals are
    /// the error tier of the lint, and lint_feature must not re-derive the
    /// rule from message text. "dialect" unless the refusal has its own
    /// ratified rule name (today: "no-scenarios", "invisible-character",
    /// "near-miss-need-tag", and "not-utf8" from `decode_feature`, which is no
    /// lint rule).
    pub rule: &'static str,
    message: String,
}

impl GherkinSyntaxError {
    /// A refusal that has its own short name (0.13.0): the message is the
    /// whole framed text, `file:line: error[name]: sentence`.
    fn framed(rule: &'static str, line: usize, text: String) -> Self {
        Self {
            line,
            rule,
            message: text,
        }
    }

    fn new(filename: &str, line: usize, msg: &str) -> Self {
        Self {
            line,
            rule: "dialect",
            message: format!("{filename}:{line}: {msg}"),
        }
    }
}

impl fmt::Display for GherkinSyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GherkinSyntaxError {}

// --- Parsed types ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub keyword: String,
    pub text: String,
    pub table: Option<Vec<Vec<String>>>,
    /// 1-based line in the .feature file. Steps expanded from a Scenario
    /// Outline keep their own source line (the SCENARIO carries the Outline's
    /// line) — verified against the node sibling by the differential parity
    /// harness (tools/parity).
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub name: String,
    pub steps: Vec<Step>,
    pub line: usize,
    pub tags: Vec<String>,
}

/// One `Scenario Outline:` as written in the source, before expansion —
/// enough for lint rules that reason about the construct rather than its
/// expanded rows. Mirrors the node sibling's `ParsedFeature.outlines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineMeta {
    pub name: String,
    pub line: usize,
    pub rows: usize,
    /// The Examples header row's column names, and its 1-based line.
    pub header: Vec<String>,
    pub header_line: usize,
    /// The placeholder names the outline's source actually references —
    /// title, step text, and step-table cells, pre-substitution, in
    /// first-appearance order. Recorded so the linter's unused-column rule
    /// reads the parser's own account of what was referenced, exactly as
    /// near-miss-keyword reads its account of what was dropped.
    pub placeholders: Vec<String>,
}

/// One line the parser dropped as narrative, recorded at its single
/// fall-through — these are exactly the silently ignored lines, and the
/// linter's near-miss-keyword rule reads them off the parse so "dropped by
/// the parser" and "checked by the lint" can never drift apart. `in_body` =
/// inside a Scenario/Outline/Background body, the scope of the step-keyword
/// half of that rule. Mirrors the node sibling's `ParsedFeature.narrative`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrativeLine {
    pub line: usize,
    /// The line's text, trimmed — as the parser saw it.
    pub text: String,
    pub in_body: bool,
}

/// One tag as written in the source, with the line it stands on: a tag above
/// `Feature:`, `Scenario:` or `Scenario Outline:`. A `Scenario`'s own `tags`
/// carry no line, and the refusal of a need tag names the tag's.
/// Mirrors the node sibling's `ParsedFeature.tagLines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagLine {
    pub tag: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFeature {
    pub feature: String,
    /// 1-based line of the `Feature:` header — the boundary the linter's
    /// pre-Feature dropped-prose check reads.
    pub feature_line: usize,
    pub background: Vec<Step>,
    pub scenarios: Vec<Scenario>,
    pub outlines: Vec<OutlineMeta>,
    pub narrative: Vec<NarrativeLine>,
    /// Every tag of the file, in source order.
    pub tag_lines: Vec<TagLine>,
}

// --- Data tables ----------------------------------------------------------------

/// A step's data table, API-compatible with cucumber's DataTable so step code
/// (and muscle memory) ports both ways.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataTable {
    raw: Vec<Vec<String>>,
}

impl DataTable {
    pub fn new(raw: Vec<Vec<String>>) -> Self {
        Self { raw }
    }

    /// A copy of every row.
    pub fn raw(&self) -> Vec<Vec<String>> {
        self.raw.clone()
    }

    /// All rows except the first (header) row.
    pub fn rows(&self) -> Vec<Vec<String>> {
        self.raw[1..].to_vec()
    }

    /// One map per non-header row, keyed by the header row.
    pub fn hashes(&self) -> Vec<HashMap<String, String>> {
        let header = &self.raw[0];
        self.raw[1..]
            .iter()
            .map(|r| header.iter().cloned().zip(r.iter().cloned()).collect())
            .collect()
    }

    /// A two-column table as a key → value map. Panics (fails the scenario)
    /// on any other shape — a silently mis-shaped lookup is a false green.
    pub fn rows_hash(&self) -> HashMap<String, String> {
        assert!(
            self.raw.iter().all(|r| r.len() == 2),
            "rows_hash() requires a table with exactly two columns"
        );
        self.raw
            .iter()
            .map(|r| (r[0].clone(), r[1].clone()))
            .collect()
    }

    /// Columns become rows.
    pub fn transpose(&self) -> DataTable {
        let cols = self.raw[0].len();
        DataTable::new(
            (0..cols)
                .map(|i| self.raw.iter().map(|r| r[i].clone()).collect())
                .collect(),
        )
    }
}

// --- Parser -----------------------------------------------------------------

fn placeholder_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<([^>]+)>").expect("static regex"))
}

/// `Given I add 5` → `("Given", "I add 5")`; None for narrative/other lines.
/// `line` must already be trimmed.
///
/// The blanks of a feature file are the space and the tab, by the contract's
/// own rule (D16): no Unicode property decides what white space is here.
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// A line or a name without the blanks at its ends.
fn trim_blank(s: &str) -> &str {
    s.trim_matches(is_blank)
}

fn step_keyword(line: &str) -> Option<(&str, &str)> {
    for kw in ["Given", "When", "Then", "And", "But", "*"] {
        if let Some(rest) = line.strip_prefix(kw) {
            if rest.starts_with(is_blank) {
                let text = rest.trim_start_matches(is_blank);
                if !text.is_empty() {
                    return Some((kw, text));
                }
            }
        }
    }
    None
}

struct OutlineAcc {
    name: String,
    steps: Vec<Step>,
    header: Option<Vec<String>>,
    header_line: usize,
    rows: Vec<Vec<String>>,
    examples_seen: bool,
    line: usize,
    tags: Vec<String>,
}

/// Where step lines currently land (the JS version's `cur` pointer).
enum Cur {
    None,
    Background,
    LastScenario,
    Outline,
}

/// Substitute `<placeholder>`s from an Examples row map; unknown placeholder
/// is a loud error (almost always a typo — it would leak `<name>` into a step).
fn subst(
    s: &str,
    map: &HashMap<&str, &str>,
    filename: &str,
    line: usize,
) -> Result<String, GherkinSyntaxError> {
    let mut out = String::new();
    let mut last = 0;
    for c in placeholder_re().captures_iter(s) {
        let m = c.get(0).expect("group 0");
        let key = c.get(1).expect("group 1").as_str();
        match map.get(key) {
            Some(v) => {
                out.push_str(&s[last..m.start()]);
                out.push_str(v);
                last = m.end();
            }
            None => {
                return Err(GherkinSyntaxError::new(
                    filename,
                    line,
                    &format!("unknown placeholder <{key}> (no matching Examples column)"),
                ))
            }
        }
    }
    out.push_str(&s[last..]);
    Ok(out)
}

fn flush_outline(
    outline: &mut Option<OutlineAcc>,
    scenarios: &mut Vec<Scenario>,
    outlines: &mut Vec<OutlineMeta>,
    filename: &str,
) -> Result<(), GherkinSyntaxError> {
    let Some(o) = outline.take() else {
        return Ok(());
    };
    if o.steps.is_empty() {
        return Err(GherkinSyntaxError::new(
            filename,
            o.line,
            &format!("Scenario Outline \"{}\" has no steps", o.name),
        ));
    }
    if !o.examples_seen {
        return Err(GherkinSyntaxError::new(
            filename,
            o.line,
            "Scenario Outline has no Examples: block",
        ));
    }
    let Some(header) = &o.header else {
        return Err(GherkinSyntaxError::new(
            filename,
            o.line,
            "Scenario Outline Examples: has no header row",
        ));
    };
    if o.rows.is_empty() {
        return Err(GherkinSyntaxError::new(
            filename,
            o.line,
            "Scenario Outline Examples: has a header but no data rows",
        ));
    }
    // Placeholder names referenced by the source, pre-substitution, in
    // first-appearance order — title first, then step text and table cells in
    // step order. Mirrors the node sibling's collection exactly.
    let mut placeholders: Vec<String> = Vec::new();
    {
        let mut collect = |s: &str| {
            for c in placeholder_re().captures_iter(s) {
                let name = c.get(1).expect("group 1").as_str();
                if !placeholders.iter().any(|p| p == name) {
                    placeholders.push(name.to_string());
                }
            }
        };
        collect(&o.name);
        for st in &o.steps {
            collect(&st.text);
            if let Some(t) = &st.table {
                for r in t {
                    for cell in r {
                        collect(cell);
                    }
                }
            }
        }
    }
    outlines.push(OutlineMeta {
        name: o.name.clone(),
        line: o.line,
        rows: o.rows.len(),
        header: header.clone(),
        header_line: o.header_line,
        placeholders,
    });
    for (i, row) in o.rows.iter().enumerate() {
        let map: HashMap<&str, &str> = header
            .iter()
            .map(String::as_str)
            .zip(row.iter().map(String::as_str))
            .collect();
        let mut steps = Vec::with_capacity(o.steps.len());
        for st in &o.steps {
            let table = match &st.table {
                None => None,
                Some(t) => {
                    let mut rows = Vec::with_capacity(t.len());
                    for r in t {
                        let mut cells = Vec::with_capacity(r.len());
                        for cell in r {
                            cells.push(subst(cell, &map, filename, o.line)?);
                        }
                        rows.push(cells);
                    }
                    Some(rows)
                }
            };
            steps.push(Step {
                keyword: st.keyword.clone(),
                text: subst(&st.text, &map, filename, o.line)?,
                table,
                line: st.line,
            });
        }
        scenarios.push(Scenario {
            name: format!("{} [{}]", subst(&o.name, &map, filename, o.line)?, i + 1),
            steps,
            line: o.line,
            tags: o.tags.clone(),
        });
    }
    Ok(())
}

/// A cell without the blanks at its ends; a line feed made by the `\n` escape
/// is an end too (what JavaScript's own trim does with it).
fn trim_cell(s: &str) -> &str {
    s.trim_matches(|c| is_blank(c) || c == '\n')
}

/// Split one `| a | b |` row into trimmed cells. Honors Gherkin cell escapes
/// (\| → |, \\ → \, \n → newline); a backslash before any other character is
/// literal. A row that does not end with a closing | is a loud error — the
/// naive split would silently drop the trailing cell.
fn split_row(
    line: &str,
    filename: &str,
    line_no: usize,
) -> Result<Vec<String>, GherkinSyntaxError> {
    let mut cells = Vec::new();
    let mut buf = String::new();
    let mut chars = line.chars().skip(1).peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some(&n @ ('|' | '\\')) => {
                    buf.push(n);
                    chars.next();
                    continue;
                }
                Some(&'n') => {
                    buf.push('\n');
                    chars.next();
                    continue;
                }
                _ => {}
            }
        }
        if c == '|' {
            cells.push(trim_cell(&buf).to_string());
            buf.clear();
            continue;
        }
        buf.push(c);
    }
    if !trim_cell(&buf).is_empty() {
        return Err(GherkinSyntaxError::new(
            filename,
            line_no,
            "table row must end with a closing |",
        ));
    }
    if cells.is_empty() {
        return Err(GherkinSyntaxError::new(
            filename,
            line_no,
            "empty table row",
        ));
    }
    Ok(cells)
}

/// The text of a feature file's bytes, or the refusal `not-utf8`: the error's
/// text is `file:line: error[not-utf8]: ...`, the line that of the first bad
/// byte (line feed bytes counted), its `rule` is "not-utf8" and `filename` is
/// printed as given. No bad byte is ever read as a replacement character.
/// `parse_feature` and `lint_feature` take text and cannot meet such a file;
/// this is how a caller that reads files gets the same refusal as the runner.
pub fn decode_feature<'a>(bytes: &'a [u8], filename: &str) -> Result<&'a str, GherkinSyntaxError> {
    characters::decode(bytes).map_err(|bad| {
        GherkinSyntaxError::framed(
            "not-utf8",
            bad.line,
            characters::not_utf8_refusal(&bad, filename),
        )
    })
}

/// The refusal of a word with no `@` on a tag line, after its place (A-22).
/// One text with the JavaScript runner (on 2026-12-30 the sibling's build did
/// not have it yet). It has no name of its own: a plain parse error.
fn not_a_tag(word: &str) -> String {
    format!(
        "the word {word} on this tag line is not a tag — a line that begins with @ holds only tags, each with its own @; begin a line of prose with another word"
    )
}

/// Parse raw .feature file contents. `filename` is used only to prefix errors.
///
/// The text is scanned first: the first character from the fixed list
/// of 236 refused numbers (invisible, direction-changing, look-alike spaces,
/// terminal control codes, a carriage return not followed by a line feed, a
/// byte-order mark after the first character) is an error with the rule
/// `invisible-character`, whose message is `file:line: error[invisible-character]: ...`
/// and nothing is read. One byte-order mark as the very first character is
/// skipped. Lines end at a line feed only; the blanks are the space and the
/// tab. Text only: bytes that are not UTF-8 are `decode_feature`'s.
///
/// A line that begins with `@` holds only tags, each with its own `@`: from the
/// first word that begins with `#` the line is a comment, and a word with no
/// `@` before that is an error.
///
/// A word of a tag line that is nearly a need tag (`@need:x`, `@needs`,
/// `@needs:Upper`, a word with no `@` beside a need tag) is an error with the
/// rule `near-miss-need-tag`, framed the same way.
pub fn parse_feature(text: &str, filename: &str) -> Result<ParsedFeature, GherkinSyntaxError> {
    // D15, D16, D65, D150: before anything is read, so nothing from a file
    // that holds a refused character is ever used. After this scan the only
    // white space left in the text is the space, the tab, the line feed and a
    // carriage return before one.
    if let Some((line, framed)) = characters::invisible_refusal(text, filename) {
        return Err(GherkinSyntaxError::framed(
            "invisible-character",
            line,
            framed,
        ));
    }
    // The one byte-order mark that is skipped, explicitly (Rust's trim does
    // not strip it); it has taken column 1 of line 1 above.
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut feature = String::new();
    let mut feature_seen = false;
    let mut feature_line = 0;
    let mut background_seen = false;
    let mut background: Vec<Step> = Vec::new();
    let mut scenarios: Vec<Scenario> = Vec::new();
    let mut outlines: Vec<OutlineMeta> = Vec::new();
    let mut narrative: Vec<NarrativeLine> = Vec::new();
    let mut cur = Cur::None;
    let mut outline: Option<OutlineAcc> = None;
    let mut in_examples = false;
    let mut feature_tags: Vec<String> = Vec::new();
    let mut pending_tags: Vec<String> = Vec::new();
    let mut tag_lines: Vec<TagLine> = Vec::new();

    let fail = |line: usize, msg: &str| -> GherkinSyntaxError {
        GherkinSyntaxError::new(filename, line, msg)
    };
    // Reject pending tags on a line that must not carry them.
    let no_tags = |pending: &[String], line_no: usize| -> Result<(), GherkinSyntaxError> {
        if pending.is_empty() {
            Ok(())
        } else {
            Err(GherkinSyntaxError::new(
                filename,
                line_no,
                &format!(
                    "tags ({}) must immediately precede Feature:, Scenario:, or Scenario Outline:",
                    pending.join(" ")
                ),
            ))
        }
    };
    // Reject a combination of semantic tags. This runner resolves @skip before
    // @todo and rejects @only; the JS sibling's runtimes each do something
    // else again — a combination cannot mean the same thing everywhere, so it
    // must not mean anything silently. (Mirrors gherkin-node-test.)
    let no_tag_conflict = |tags: &[String], line_no: usize| -> Result<(), GherkinSyntaxError> {
        let mut semantic: Vec<&str> = Vec::new();
        for t in tags {
            if matches!(t.as_str(), "@skip" | "@todo" | "@only") && !semantic.contains(&t.as_str())
            {
                semantic.push(t);
            }
        }
        if semantic.len() > 1 {
            return Err(GherkinSyntaxError::new(
                filename,
                line_no,
                &format!(
                    "conflicting tags ({}) — @skip/@todo/@only are mutually exclusive; keep exactly one",
                    semantic.join(" ")
                ),
            ));
        }
        Ok(())
    };

    let mut line_no = 0;
    for raw in text.split('\n') {
        line_no += 1;
        // Lines end at a line feed only; a carriage return left in the text
        // stands before one (the scan above refuses every other).
        let line = trim_blank(raw.strip_suffix('\r').unwrap_or(raw));
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('@') {
            // The tags end at the first word that begins with `#`; the rest
            // of the line is a comment (ruled 2026-12-29, A-22). A `#` inside
            // a tag is part of the tag.
            let tags: Vec<&str> = line
                .split(is_blank)
                .filter(|t| !t.is_empty())
                .take_while(|t| !t.starts_with('#'))
                .collect();
            for t in &tags {
                // A near-miss of a semantic tag (@Skip, @SKIP, @Todo…) would be
                // silently inert. Reject it loudly.
                let lower = t.to_lowercase();
                if ["@skip", "@todo", "@only"].contains(&lower.as_str()) && *t != lower {
                    return Err(fail(
                        line_no,
                        &format!("tag {t} looks like {lower} but isn't exact — a near-miss tag is silently inert; use lowercase"),
                    ));
                }
            }
            // D141, D144: a word of the line that is nearly a need tag, in the
            // shapes that need no declaration to be judged. The other shapes
            // are judged where the declarations are known (`needs::Host`).
            if let Some(message) = needs::near_miss_on_line(&tags) {
                let place = refusal::Place::Line {
                    file: filename.to_string(),
                    line: line_no as u32,
                };
                return Err(GherkinSyntaxError::framed(
                    "near-miss-need-tag",
                    line_no,
                    refusal::frame_text(refusal::RefusalName::NearMissNeedTag, &place, &message),
                ));
            }
            // A-22: a tag line holds only tags. A word with no `@` that is
            // not a near miss of a need tag refuses the file, so that a line
            // of prose never parks a scenario.
            if let Some(word) = tags.iter().find(|t| !t.starts_with('@')) {
                return Err(fail(line_no, &not_a_tag(word)));
            }
            for t in tags {
                tag_lines.push(TagLine {
                    tag: t.to_string(),
                    line: line_no,
                });
                pending_tags.push(t.to_string());
            }
            continue;
        }

        // Reject constructs that would otherwise be silently mis-parsed.
        if line.starts_with("\"\"\"") || line.starts_with("```") {
            return Err(fail(
                line_no,
                "doc strings (\"\"\" / ```) are not supported",
            ));
        }
        if line.starts_with("Rule:") {
            return Err(fail(line_no, "the Rule: keyword is not supported"));
        }

        if let Some(rest) = line.strip_prefix("Feature:") {
            if feature_seen {
                return Err(fail(line_no, "multiple Feature: blocks in one file"));
            }
            flush_outline(&mut outline, &mut scenarios, &mut outlines, filename)?;
            feature = trim_blank(rest).to_string();
            feature_seen = true;
            feature_line = line_no;
            feature_tags = std::mem::take(&mut pending_tags);
            no_tag_conflict(&feature_tags, line_no)?;
            cur = Cur::None;
            in_examples = false;
            continue;
        }
        if line.starts_with("Background:") {
            no_tags(&pending_tags, line_no)?;
            if background_seen {
                return Err(fail(line_no, "multiple Background: blocks"));
            }
            // Expand any pending outline first, so the check below sees it.
            flush_outline(&mut outline, &mut scenarios, &mut outlines, filename)?;
            if !scenarios.is_empty() {
                return Err(fail(line_no, "Background: must appear before any Scenario"));
            }
            cur = Cur::Background;
            background_seen = true;
            in_examples = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("Scenario Outline:") {
            flush_outline(&mut outline, &mut scenarios, &mut outlines, filename)?;
            let mut tags = feature_tags.clone();
            tags.extend(std::mem::take(&mut pending_tags));
            no_tag_conflict(&tags, line_no)?;
            outline = Some(OutlineAcc {
                name: trim_blank(rest).to_string(),
                steps: Vec::new(),
                header: None,
                header_line: 0,
                rows: Vec::new(),
                examples_seen: false,
                line: line_no,
                tags,
            });
            cur = Cur::Outline;
            in_examples = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("Scenario:") {
            flush_outline(&mut outline, &mut scenarios, &mut outlines, filename)?;
            let mut tags = feature_tags.clone();
            tags.extend(std::mem::take(&mut pending_tags));
            no_tag_conflict(&tags, line_no)?;
            scenarios.push(Scenario {
                name: trim_blank(rest).to_string(),
                steps: Vec::new(),
                line: line_no,
                tags,
            });
            cur = Cur::LastScenario;
            in_examples = false;
            continue;
        }
        if line.starts_with("Examples:") {
            no_tags(&pending_tags, line_no)?;
            let Some(o) = outline.as_mut() else {
                return Err(fail(line_no, "Examples: outside a Scenario Outline"));
            };
            if o.examples_seen {
                return Err(fail(
                    line_no,
                    "multiple Examples: blocks per Scenario Outline are not supported",
                ));
            }
            o.examples_seen = true;
            in_examples = true;
            continue;
        }
        if let Some((keyword, step_text)) = step_keyword(line) {
            no_tags(&pending_tags, line_no)?;
            if in_examples {
                return Err(fail(
                    line_no,
                    "step after an Examples: table (steps must precede Examples)",
                ));
            }
            let step = Step {
                keyword: keyword.to_string(),
                text: step_text.to_string(),
                table: None,
                line: line_no,
            };
            match cur {
                Cur::None => return Err(fail(line_no, "step before any Scenario or Background")),
                Cur::Background => background.push(step),
                Cur::LastScenario => scenarios
                    .last_mut()
                    .expect("scenario exists")
                    .steps
                    .push(step),
                Cur::Outline => outline.as_mut().expect("outline exists").steps.push(step),
            }
            continue;
        }
        if line.starts_with('|') {
            no_tags(&pending_tags, line_no)?;
            let cells = split_row(line, filename, line_no)?;
            if in_examples {
                let o = outline.as_mut().expect("in_examples implies outline");
                match &o.header {
                    None => {
                        o.header = Some(cells);
                        o.header_line = line_no;
                    }
                    Some(h) if cells.len() != h.len() => {
                        return Err(fail(
                            line_no,
                            &format!(
                                "Examples row has {} cell(s); header has {}",
                                cells.len(),
                                h.len()
                            ),
                        ))
                    }
                    Some(_) => o.rows.push(cells),
                }
                continue;
            }
            let steps = match cur {
                Cur::None => {
                    return Err(fail(line_no, "table row before any Scenario or Background"))
                }
                Cur::Background => &mut background,
                Cur::LastScenario => &mut scenarios.last_mut().expect("scenario exists").steps,
                Cur::Outline => &mut outline.as_mut().expect("outline exists").steps,
            };
            // A table row after a step is that step's data table.
            let Some(last) = steps.last_mut() else {
                return Err(fail(line_no, "table row without a preceding step"));
            };
            match &mut last.table {
                None => last.table = Some(vec![cells]),
                Some(t) if cells.len() != t[0].len() => {
                    return Err(fail(
                        line_no,
                        &format!(
                            "table row has {} cell(s); this step's table has {}",
                            cells.len(),
                            t[0].len()
                        ),
                    ))
                }
                Some(t) => t.push(cells),
            }
            continue;
        }
        // Anything else (Feature narrative: "As a…/I want…/So that…") is
        // ignored — but recorded: see NarrativeLine.
        narrative.push(NarrativeLine {
            line: line_no,
            text: line.to_string(),
            in_body: !matches!(cur, Cur::None),
        });
    }
    flush_outline(&mut outline, &mut scenarios, &mut outlines, filename)?;
    if !pending_tags.is_empty() {
        return Err(fail(
            line_no,
            &format!("dangling tags ({}) at end of file", pending_tags.join(" ")),
        ));
    }
    if !feature_seen {
        return Err(fail(line_no, "no Feature: line found"));
    }
    // A scenario with no steps would run zero assertions and pass vacuously. This
    // also catches step lines silently dropped as narrative (e.g. a misspelled or
    // non-English keyword) when they were a scenario's only steps.
    for sc in &scenarios {
        if sc.steps.is_empty() {
            return Err(fail(
                sc.line,
                &format!("Scenario \"{}\" has no steps", sc.name),
            ));
        }
    }
    // A Feature with no scenarios is the same hazard one level up: the file
    // registers nothing, contributes zero assertions, and reads as a passing
    // file to every consumer. If a construct near miss is why the file is
    // empty ("scenario: s"), name it — lint_feature returns early on a
    // dialect error, so its near-miss scan never runs for this file. Message
    // text (hint included) is byte-identical to the node sibling: it is part
    // of the --lint parity contract.
    if scenarios.is_empty() {
        let mut hint = String::new();
        for n in &narrative {
            if let Some((shown, exact)) = near_miss_construct(&n.text) {
                if shown != exact {
                    hint = format!(
                        " (line {} \"{}\" is not the exact construct keyword \"{}\")",
                        n.line, shown, exact
                    );
                    break;
                }
            }
        }
        let mut e = fail(
            feature_line,
            &format!(
                "Feature \"{feature}\" has no scenarios — the file enforces nothing and would read as passing{hint}"
            ),
        );
        e.rule = "no-scenarios";
        return Err(e);
    }
    Ok(ParsedFeature {
        feature,
        feature_line,
        background,
        scenarios,
        outlines,
        narrative,
        tag_lines,
    })
}

// --- Linter -------------------------------------------------------------------

/// A lint finding's rule. The string forms (`as_str`) match the node sibling
/// exactly, so differential parity can compare finding streams byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LintRule {
    Dialect,
    NoScenarios,
    /// A character from the fixed list of refused characters (0.13.0).
    InvisibleCharacter,
    /// A tag, or a word of a tag line, that is nearly a need tag (0.13.0).
    NearMissNeedTag,
    NoThen,
    VagueThen,
    SingleRowOutline,
    NearMissKeyword,
    DroppedProse,
    DuplicateTitle,
    UnusedColumn,
    StrictTag,
}

impl LintRule {
    pub fn as_str(self) -> &'static str {
        match self {
            LintRule::Dialect => "dialect",
            LintRule::NoScenarios => "no-scenarios",
            LintRule::InvisibleCharacter => "invisible-character",
            LintRule::NearMissNeedTag => "near-miss-need-tag",
            LintRule::NoThen => "no-then",
            LintRule::VagueThen => "vague-then",
            LintRule::SingleRowOutline => "single-row-outline",
            LintRule::NearMissKeyword => "near-miss-keyword",
            LintRule::DroppedProse => "dropped-prose",
            LintRule::DuplicateTitle => "duplicate-title",
            LintRule::UnusedColumn => "unused-column",
            LintRule::StrictTag => "strict-tag",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LintSeverity {
    Error,
    Warn,
}

impl LintSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            LintSeverity::Error => "error",
            LintSeverity::Warn => "warn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    pub rule: LintRule,
    pub severity: LintSeverity,
    pub line: usize,
    pub message: String,
}

/// A duplicated construct title, as reported by the linter's duplicate-title
/// rule and refused by the runner (a failing trial, the @only mechanism) —
/// shared so the two can never disagree about what counts as a duplicate.
/// Mirrors the node sibling's duplicateTitles(): source-level titles compared
/// pre-expansion (two outlines sharing a title expand to byte-identical test
/// names — the [n] suffix indexes rows within ONE outline), plus a
/// post-expansion backstop for collisions with source-distinct titles (a
/// plain scenario literally titled "adds 1 [1]").
struct DuplicateTitle {
    kind: &'static str,
    title: String,
    line: usize,
    first_line: usize,
}

fn duplicate_titles(parsed: &ParsedFeature) -> Vec<DuplicateTitle> {
    let outline_lines: HashSet<usize> = parsed.outlines.iter().map(|o| o.line).collect();
    let mut constructs: Vec<(&'static str, &str, usize)> = parsed
        .scenarios
        .iter()
        .filter(|sc| !outline_lines.contains(&sc.line))
        .map(|sc| ("Scenario", sc.name.as_str(), sc.line))
        .chain(
            parsed
                .outlines
                .iter()
                .map(|o| ("Scenario Outline", o.name.as_str(), o.line)),
        )
        .collect();
    constructs.sort_by_key(|(_, _, line)| *line);
    let mut first_at: HashMap<&str, usize> = HashMap::new();
    let mut dupes: Vec<DuplicateTitle> = Vec::new();
    for (kind, title, line) in constructs {
        match first_at.get(title) {
            Some(&first) => dupes.push(DuplicateTitle {
                kind,
                title: title.to_string(),
                line,
                first_line: first,
            }),
            None => {
                first_at.insert(title, line);
            }
        }
    }
    // Post-expansion backstop — see the doc comment above. Source dupes are
    // reported with better messages; this pass only adds collisions those
    // didn't imply. (Rows of one outline can never collide with each other —
    // the [n] suffix increments per row.)
    let mut flagged_lines: HashSet<usize> = dupes.iter().map(|d| d.line).collect();
    let mut name_at: HashMap<&str, usize> = HashMap::new();
    for sc in &parsed.scenarios {
        match name_at.get(sc.name.as_str()) {
            None => {
                name_at.insert(sc.name.as_str(), sc.line);
            }
            Some(&prev) => {
                if flagged_lines.contains(&sc.line) {
                    continue;
                }
                dupes.push(DuplicateTitle {
                    kind: "Scenario",
                    title: sc.name.clone(),
                    line: sc.line,
                    first_line: prev,
                });
                flagged_lines.insert(sc.line);
            }
        }
    }
    dupes.sort_by_key(|d| d.line);
    dupes
}

/// Words that make a Then assert nothing checkable. Deliberately short —
/// corpus evidence (see the node sibling's 0.4.0 commit) shows morphological
/// broadening false-positives real specs while catching zero real vagueness.
/// `(?-u:…)` pins the whole match to ASCII semantics — word boundaries AND
/// case folding — matching JS's non-unicode `/i` exactly. With Unicode
/// folding on, `(?i)` would match the Kelvin sign `K` (U+212A) as `k`, which
/// JS's `/i` refuses to fold; the adversarial review caught this divergence
/// live (a `worKs` Then flagged here, silent in node).
fn vague_then_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?-u:\b(works|correctly|properly|as expected|handles|appropriate)\b)")
            .expect("static regex")
    })
}

fn is_primary(kw: &str) -> bool {
    matches!(kw, "Given" | "When" | "Then")
}

/// JS's `\s` (and `String.prototype.trim`'s set, minus nothing we meet in
/// practice): the near-miss scans below run over text the node sibling scans
/// with non-unicode `\s`, so the whitespace set is pinned to JS's rather than
/// `char::is_whitespace` (which adds U+0085 NEL and lacks U+FEFF — the same
/// divergence class the vague-then regex pins against, caught live there).
fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn skip_js_ws(text: &str, at: usize) -> usize {
    at + text[at..]
        .chars()
        .take_while(|c| js_ws(*c))
        .map(char::len_utf8)
        .sum::<usize>()
}

/// ASCII case-insensitive prefix match at a byte offset — exactly the folding
/// JS's non-unicode `/i` applies to an ASCII pattern (no `ſ`→`s`, no Kelvin
/// `K`→`k`). Returns the offset past the word; ASCII match implies a char
/// boundary.
fn match_ascii_ci(text: &str, at: usize, word: &str) -> Option<usize> {
    let rest = &text.as_bytes()[at..];
    if rest.len() >= word.len() && rest[..word.len()].eq_ignore_ascii_case(word.as_bytes()) {
        Some(at + word.len())
    } else {
        None
    }
}

/// The construct-header half of near-miss-keyword: a construct word (any
/// case, any spacing) followed by a colon. Mirrors the node sibling's
/// `/^(feature|background|scenario\s*outline|scenario|examples)\s*:/i` —
/// ordered alternatives, first match wins. `Rule:` is deliberately absent:
/// its exact form is itself a dialect error, so a near miss is not a rescue —
/// and "rule: never deploy on Friday" is plausible prose. Returns the matched
/// prefix (through the colon) and the one exact form.
fn near_miss_construct(text: &str) -> Option<(&str, &'static str)> {
    const CONSTRUCTS: [(&str, Option<&str>, &str); 5] = [
        ("feature", None, "Feature:"),
        ("background", None, "Background:"),
        ("scenario", Some("outline"), "Scenario Outline:"),
        ("scenario", None, "Scenario:"),
        ("examples", None, "Examples:"),
    ];
    for (first, second, exact) in CONSTRUCTS {
        let Some(mut pos) = match_ascii_ci(text, 0, first) else {
            continue;
        };
        if let Some(second) = second {
            let Some(p) = match_ascii_ci(text, skip_js_ws(text, pos), second) else {
                continue;
            };
            pos = p;
        }
        let end = skip_js_ws(text, pos);
        if text[end..].starts_with(':') {
            return Some((&text[..end + 1], exact));
        }
    }
    None
}

/// The step-keyword half: the line's first word, provided it is followed by
/// whitespace and further text — a bare "given" could not have been a step at
/// any casing. Mirrors the node sibling's `/^(\S+)\s+\S/`.
fn first_word_of_step_shape(text: &str) -> Option<&str> {
    let word_end = text.find(js_ws)?;
    if word_end == 0 || skip_js_ws(text, word_end) == text.len() {
        return None;
    }
    Some(&text[..word_end])
}

fn step_keyword_exact(lower: &str) -> Option<&'static str> {
    // `*` is excluded: it has no case variants, so it cannot be a near miss.
    match lower {
        "given" => Some("Given"),
        "when" => Some("When"),
        "then" => Some("Then"),
        "and" => Some("And"),
        "but" => Some("But"),
        _ => None,
    }
}

/// Lint one feature file's text: the dialect gate plus deterministic spec
/// lints. Pure text-in/findings-out — no filesystem, no environment, no test
/// registration — for holding `.feature` files to this dialect and quality
/// floor in a repo whose executor is something else (cucumber-rs, or the
/// node sibling's runners). The node sibling ships the same function with
/// IDENTICAL finding text, verified differentially by tools/parity.
///
/// Rules:
///  - `dialect` (error): the text is outside the supported subset — the exact
///    GherkinSyntaxError as a finding. The parser stops at the first
///    violation, so a dialect finding is always alone.
///  - `no-then` (warn): a scenario whose own steps never resolve to Then — it
///    runs code but asserts nothing. And/But/* inherit the preceding primary
///    keyword, resolved across the Background boundary.
///  - `vague-then` (warn): a Then-resolved step containing a word from the
///    banned-vagueness list above.
///  - `single-row-outline` (warn): a Scenario Outline with one Examples row —
///    a scenario with extra ceremony, and usually a missing case.
///  - `near-miss-keyword` (warn): a silently dropped line that was almost
///    certainly meant as syntax, read off the parser's own record of the
///    lines it ignored as narrative (`ParsedFeature.narrative`). Two shapes:
///    inside a scenario or Background body, a first word matching a step
///    keyword case-insensitively but not exactly (`when I add 5`) — the
///    requirement it stated is gone; and anywhere, a line shaped like a
///    construct header but not in the one exact form the parser recognizes
///    (`scenario: b`, `Scenario : b`) — the construct never starts, and a
///    lowercase `scenario:` merges its steps into the PREVIOUS scenario,
///    unseeable by the no-steps guard and `no-then` because the scenario
///    never exists. The step check is scoped to bodies (the Feature narrative
///    is prose by design); the construct check is not (the trailing colon is
///    syntax-shaped anywhere). `Rule:` is exempt — see near_miss_construct.
///  - `duplicate-title` (error): a Scenario or Scenario Outline title already
///    used earlier in the file. Titles are the runner's only handle on a
///    scenario — the @only rejection prescribes name-filter focus, and a
///    duplicated title breaks it silently: the filter matches both copies,
///    and two outlines sharing a title expand to byte-identical trial names
///    (the `[n]` suffix indexes rows within one outline, not across outlines).
///    Compared pre-expansion, with a post-expansion backstop. The runner
///    refuses the file too (a failing trial, the @only mechanism), which is
///    why this one is an error.
///  - `unused-column` (warn): an Examples column no `<placeholder>` in the
///    outline's title, steps, or step tables ever references — a case someone
///    wrote down that no assertion consumes. The inverse direction (a
///    placeholder with no matching column) is already a dialect error.
///    Reported at the header row's line. Deliberately a warn: a leading label
///    column (`| case | … |`) kept for the human reader is legitimate style.
///
/// Findings from a Scenario Outline land once per source construct — except a
/// vagueness introduced BY a placeholder substitution, which lands for exactly
/// the rows that produce it. Severity is descriptive, not policy: the
/// wip-style debt register (filtering by rule) belongs to the consumer.
pub fn lint_feature(text: &str, filename: &str) -> Vec<LintFinding> {
    lint_feature_impl(text, filename, false)
}

/// Strict mode is one bit: every warning from `lint_feature` is promoted to
/// an error — same rule, same line, same message — and the strict-only rule
/// `strict-tag` joins in (a `@skip` or `@only` tag is an error: reviewed
/// output carries no silent debt or focus; reported at the header line of
/// each construct the tag reaches). `@todo` is deliberately exempt
/// (visionary ruling, 2026-08-03): the stale-@todo inversion polices it at
/// run time, so a committed @todo is honest, visible, self-retiring debt.
/// Nothing is ever removed or reworded by promotion, so a strict-clean file
/// is clean in default mode by construction. There is no relaxed mode:
/// strict promotes, nothing demotes. New rules pass the four admission tests
/// of the node sibling's docs/lint-admission.md, which binds this crate in
/// lockstep.
pub fn lint_feature_strict(text: &str, filename: &str) -> Vec<LintFinding> {
    lint_feature_impl(text, filename, true)
}

// What strict mode says about each semantic tag — byte-identical to the node
// sibling. Every message derives its fix from the finding alone (admission
// test 1), and every fix is a diff in the reviewed file (admission test 2).
fn strict_tag_message(tag: &str) -> &'static str {
    match tag {
        "@skip" => "tag \"@skip\" has no place in reviewed output — a committed skip hides this scenario from every run, debt with no ledger entry; make the scenario pass or delete it",
        "@only" => "tag \"@only\" has no place in reviewed output — focus is a per-run flag (--test-name-pattern / -t / --filter), never a committed edit; remove the tag",
        _ => unreachable!("strict_tag_message covers exactly the strict-flagged tags"),
    }
}

fn lint_feature_impl(text: &str, filename: &str, strict: bool) -> Vec<LintFinding> {
    type Seen = HashSet<(LintRule, usize, String)>;
    // Identical (rule, line, message) triples collapse: expanded outline rows
    // share their source lines, so a row-independent finding lands once while
    // a substitution-dependent one (different message text) lands per row.
    fn add(
        findings: &mut Vec<LintFinding>,
        seen: &mut Seen,
        rule: LintRule,
        severity: LintSeverity,
        line: usize,
        message: String,
    ) {
        if seen.insert((rule, line, message.clone())) {
            findings.push(LintFinding {
                rule,
                severity,
                line,
                message,
            });
        }
    }
    fn warn(
        findings: &mut Vec<LintFinding>,
        seen: &mut Seen,
        rule: LintRule,
        line: usize,
        message: String,
    ) {
        add(findings, seen, rule, LintSeverity::Warn, line, message);
    }
    fn check_vague(findings: &mut Vec<LintFinding>, seen: &mut Seen, st: &Step) {
        if let Some(m) = vague_then_re().find(&st.text) {
            warn(
                findings,
                seen,
                LintRule::VagueThen,
                st.line,
                format!(
                    "vague Then \"{}\" — \"{}\" is not a checkable outcome; name the observable result. If the binding proves less than the step promised, strengthen the binding or record the narrowing as a ruling; rewording the step down to what the binding proves is a contract change",
                    st.text,
                    m.as_str()
                ),
            );
        }
    }

    let parsed = match parse_feature(text, filename) {
        Ok(p) => p,
        Err(e) => {
            // The structured finding already carries .line; strip the parser's
            // file:line prefix so consumers composing "file:line: message"
            // from the finding don't print it twice.
            // A named refusal also drops its `error[name]: ` (A1): the finding's
            // rule is the name, so the printed line says it once.
            let msg = e.to_string();
            let rule = match e.rule {
                "no-scenarios" => LintRule::NoScenarios,
                "invisible-character" => LintRule::InvisibleCharacter,
                "near-miss-need-tag" => LintRule::NearMissNeedTag,
                _ => LintRule::Dialect,
            };
            let named = match rule {
                LintRule::InvisibleCharacter | LintRule::NearMissNeedTag => {
                    format!("error[{}]: ", rule.as_str())
                }
                _ => String::new(),
            };
            let prefix = format!("{filename}:{}: {named}", e.line);
            let message = msg.strip_prefix(&prefix).unwrap_or(&msg).to_string();
            return vec![LintFinding {
                rule,
                severity: LintSeverity::Error,
                line: e.line,
                message,
            }];
        }
    };

    let mut findings: Vec<LintFinding> = Vec::new();
    let mut seen: Seen = HashSet::new();

    // Background steps are shared by every scenario: resolve and lint them once.
    let mut bg_last: Option<&str> = None;
    for st in &parsed.background {
        if is_primary(&st.keyword) {
            bg_last = Some(st.keyword.as_str());
        }
        if bg_last == Some("Then") {
            check_vague(&mut findings, &mut seen, st);
        }
    }

    let outline_by_line: HashMap<usize, &OutlineMeta> =
        parsed.outlines.iter().map(|o| (o.line, o)).collect();
    for sc in &parsed.scenarios {
        let outline = outline_by_line.get(&sc.line).copied();
        let mut last = bg_last;
        let mut has_then = false;
        for st in &sc.steps {
            if is_primary(&st.keyword) {
                last = Some(st.keyword.as_str());
            }
            if last == Some("Then") {
                has_then = true;
                check_vague(&mut findings, &mut seen, st);
            }
        }
        if !has_then {
            let label = match outline {
                Some(o) => format!("Scenario Outline \"{}\"", o.name),
                None => format!("Scenario \"{}\"", sc.name),
            };
            warn(
                &mut findings,
                &mut seen,
                LintRule::NoThen,
                sc.line,
                format!("{label} has no Then step — it runs code but asserts nothing"),
            );
        }
    }

    for o in &parsed.outlines {
        if o.rows == 1 {
            warn(
                &mut findings,
                &mut seen,
                LintRule::SingleRowOutline,
                o.line,
                format!(
                    "Scenario Outline \"{}\" has one Examples row — a scenario with extra ceremony, and usually a missing case",
                    o.name
                ),
            );
        }
        // unused-column: read off the parser's own record of which placeholder
        // names the outline's source references (OutlineMeta.placeholders), so
        // the rule cannot disagree with the substitution that actually ran.
        for col in &o.header {
            if !o.placeholders.contains(col) {
                warn(
                    &mut findings,
                    &mut seen,
                    LintRule::UnusedColumn,
                    o.header_line,
                    format!(
                        "Examples column \"{col}\" is never referenced by Scenario Outline \"{}\" — a case written down that no step or title consumes",
                        o.name
                    ),
                );
            }
        }
    }

    // duplicate-title: an error, not a warn — the runner refuses the file (a
    // failing trial, the @only mechanism), because a duplicated title breaks
    // name-filter selection. Message is runner-neutral: finding text is part
    // of the byte-for-byte parity contract with the node sibling.
    for d in duplicate_titles(&parsed) {
        add(
            &mut findings,
            &mut seen,
            LintRule::DuplicateTitle,
            LintSeverity::Error,
            d.line,
            format!(
                "{} title \"{}\" repeats line {}'s — the title is the runner's only handle on a scenario (name-filter selection, failure reports), and duplicates cannot be told apart",
                d.kind, d.title, d.first_line
            ),
        );
    }

    // near-miss-keyword. Walks the narrative lines the parser recorded as it
    // dropped them — the parser's fall-through IS the definition of "silently
    // dropped", so the rule cannot drift from the parse. A correctly cased
    // step or an exact construct header never appears here: the parser
    // consumed it. Message text is byte-identical to the node sibling.
    let mut near_missed: HashSet<usize> = HashSet::new();
    for n in &parsed.narrative {
        if let Some((shown, exact)) = near_miss_construct(&n.text) {
            if shown != exact {
                near_missed.insert(n.line);
                warn(
                    &mut findings,
                    &mut seen,
                    LintRule::NearMissKeyword,
                    n.line,
                    format!(
                        "\"{shown}\" is not the construct keyword \"{exact}\" — constructs are recognized only in that exact form, so this line is parsed as narrative: the construct never starts, and what follows it belongs to whatever came before"
                    ),
                );
            }
            continue;
        }
        // Step keywords are checked only inside a body: the Feature narrative
        // is prose by design and may open a sentence with "when" or "and".
        if !n.in_body {
            continue;
        }
        let Some(word) = first_word_of_step_shape(&n.text) else {
            continue;
        };
        if let Some(exact) = step_keyword_exact(&word.to_lowercase()) {
            if word != exact {
                near_missed.insert(n.line);
                warn(
                    &mut findings,
                    &mut seen,
                    LintRule::NearMissKeyword,
                    n.line,
                    format!(
                        "\"{word}\" is not the step keyword \"{exact}\" — keywords are exact-case, so this line is parsed as narrative and its requirement is silently dropped"
                    ),
                );
            }
        }
    }

    // dropped-prose: the floor under near-miss-keyword — every in-body
    // narrative line the walk above did not claim gets a finding, so no line
    // inside a body vanishes in silence. Near miss keeps its lines: it is
    // the sharper diagnosis, and one finding per dropped line is the
    // accounting contract. Message text is byte-identical to the node
    // sibling.
    // Lines ABOVE the Feature: header are covered too (ratified 2026-08-03,
    // owner queue): they are under no Feature, so the narrative exemption
    // does not apply — only tags and # comments live up there.
    for n in &parsed.narrative {
        if near_missed.contains(&n.line) {
            continue;
        }
        if n.line < parsed.feature_line {
            warn(
                &mut findings,
                &mut seen,
                LintRule::DroppedProse,
                n.line,
                format!(
                    "\"{}\" precedes the Feature: line — the parser drops it silently and it enforces nothing; move it below the Feature: header, or make it a # comment",
                    n.text
                ),
            );
            continue;
        }
        if !n.in_body {
            continue;
        }
        warn(
            &mut findings,
            &mut seen,
            LintRule::DroppedProse,
            n.line,
            format!(
                "\"{}\" is not a step — the parser drops this line silently and it enforces nothing; make it a Given/When/Then step, or a # comment if it is commentary",
                n.text
            ),
        );
    }

    if strict {
        // strict-tag: reviewed output carries no committed debt or focus —
        // see lint_feature_strict. Reported at the header line of each
        // construct the tag reaches; expanded outline rows share their
        // source line and tags, so the dedup collapses them to one finding
        // per construct.
        // @todo is deliberately NOT here (visionary ruling, 2026-08-03
        // review, position 17): the stale-@todo inversion polices the tag at
        // run time — a @todo that still fails is honest declared debt
        // reviewed output may carry, and one that passes is already red.
        for sc in &parsed.scenarios {
            for tag in ["@skip", "@only"] {
                if sc.tags.iter().any(|t| t == tag) {
                    add(
                        &mut findings,
                        &mut seen,
                        LintRule::StrictTag,
                        LintSeverity::Error,
                        sc.line,
                        strict_tag_message(tag).to_string(),
                    );
                }
            }
        }
        // Promotion is one bit, applied last: same rule, same line, same
        // message. Strict may add findings and raise severity — never remove
        // or reword — so a strict-clean file is clean in default mode by
        // construction.
        for f in &mut findings {
            if f.severity == LintSeverity::Warn {
                f.severity = LintSeverity::Error;
            }
        }
    }

    // Stable sort: line ties keep push order, matching the node sibling.
    findings.sort_by_key(|f| f.line);
    findings
}

// --- World context ------------------------------------------------------------

/// Per-scenario execution context: the feature's typed World plus `defer`.
///
/// `ctx.defer(f)` registers scenario-scoped cleanup: deferred closures run in
/// reverse (LIFO) order after the steps, INCLUDING when a step panicked — so a
/// failing assertion can't leak temp dirs/processes. The step failure, if any,
/// outranks cleanup errors; with no step failure the first cleanup error fails
/// the scenario.
type DeferFn<W> = Box<dyn FnOnce(&mut W)>;

pub struct Ctx<W> {
    pub world: W,
    deferred: Vec<DeferFn<W>>,
}

impl<W> Ctx<W> {
    pub fn new(world: W) -> Self {
        Self {
            world,
            deferred: Vec::new(),
        }
    }

    pub fn defer(&mut self, f: impl FnOnce(&mut W) + 'static) {
        self.deferred.push(Box::new(f));
    }
}

// --- Step registry ----------------------------------------------------------

type StepFn<W> = Box<dyn Fn(&mut Ctx<W>, &[String], Option<&DataTable>) + Send + Sync>;

/// One feature's step definitions, matched against a typed World `W`.
/// There is no global registry: each feature gets its own, so one feature's
/// patterns can never match another feature's steps.
pub struct StepRegistry<W> {
    /// Each definition with the place of the line that defined it (`#[track_caller]`).
    defs: Vec<(Regex, StepFn<W>, &'static Location<'static>)>,
}

impl<W> Default for StepRegistry<W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W> StepRegistry<W> {
    pub fn new() -> Self {
        Self { defs: Vec::new() }
    }

    /// Register a step by regex source. Capture groups become the step's
    /// `args` (as strings — parse them in the step). An invalid pattern is a
    /// configuration error and panics loudly.
    ///
    /// The pattern must be written in the whole-sentence form (0.13.0): it
    /// starts with `^`, ends with `$`, keeps every `|` inside a group, and has
    /// no multi-line flag (`(?m)`, `(?m:...)`). A flag marker goes after the
    /// `^`: `^(?i)the counter is (\d+)$`. Any other pattern is
    /// refused here, binds nothing, and panics with
    /// `<file>:<line>: error[whole-sentence]: ...`, naming every fault and the
    /// pattern in the accepted form. The check reads how the pattern is
    /// written, never what it means. The refusal is on record for the rest of
    /// the process: a run that holds one is red and places no manifest, even
    /// if the panic is caught. The place is the line that called `define`; a
    /// helper of your own that calls `define` is that place, unless the helper
    /// is itself `#[track_caller]`.
    #[track_caller]
    pub fn define(
        &mut self,
        pattern: &str,
        f: impl Fn(&mut Ctx<W>, &[String], Option<&DataTable>) + Send + Sync + 'static,
    ) -> &mut Self {
        let re =
            Regex::new(pattern).unwrap_or_else(|e| panic!("invalid step pattern {pattern:?}: {e}"));
        if let Some(message) = refusal::whole_sentence_message(pattern) {
            let place = refusal::caller_place(Location::caller(), "definition");
            refusal::raise(refusal::RefusalName::WholeSentence, place, &message);
        }
        self.defs.push((re, Box::new(f), Location::caller()));
        self
    }

    /// Register a step matched as an exact literal (escaped and anchored).
    /// A literal is not a pattern: the whole-sentence check never refuses it.
    #[track_caller]
    pub fn define_exact(
        &mut self,
        text: &str,
        f: impl Fn(&mut Ctx<W>, &[String], Option<&DataTable>) + Send + Sync + 'static,
    ) -> &mut Self {
        let pattern = format!("^{}$", regex::escape(text));
        let re = Regex::new(&pattern).expect("an escaped, anchored literal is a valid pattern");
        self.defs.push((re, Box::new(f), Location::caller()));
        self
    }

    /// First definition matching `text` → (definition index, capture args).
    pub fn find(&self, text: &str) -> Option<(usize, Vec<String>)> {
        for (i, (re, _, _)) in self.defs.iter().enumerate() {
            if let Some(c) = re.captures(text) {
                let args = (1..c.len())
                    .map(|g| c.get(g).map(|m| m.as_str().to_string()).unwrap_or_default())
                    .collect();
                return Some((i, args));
            }
        }
        None
    }

    /// Indices of ALL definitions matching `text` (the ambiguity guard).
    pub fn matching(&self, text: &str) -> Vec<usize> {
        self.defs
            .iter()
            .enumerate()
            .filter(|(_, (re, _, _))| re.is_match(text))
            .map(|(i, _)| i)
            .collect()
    }
}

// --- Snippets ----------------------------------------------------------------

/// Build a paste-ready step definition for an unbound step: numbers become
/// (\d+) / ([\d.]+) captures, "quoted strings" become `"([^"]*)"`, everything
/// else is regex-escaped. The generated body PANICS — an empty body would turn
/// the pasted definition into an instant vacuous pass, the exact failure mode
/// this harness exists to prevent.
pub fn build_snippet(text: &str) -> String {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let token = TOKEN.get_or_init(|| Regex::new(r#""[^"]*"|\d+(?:\.\d+)?"#).expect("static regex"));
    let mut src = String::new();
    let mut last = 0;
    for m in token.find_iter(text) {
        src.push_str(&regex::escape(&text[last..m.start()]));
        src.push_str(if m.as_str().starts_with('"') {
            "\"([^\"]*)\""
        } else if m.as_str().contains('.') {
            r"([\d.]+)"
        } else {
            r"(\d+)"
        });
        last = m.end();
    }
    src.push_str(&regex::escape(&text[last..]));
    format!(
        "reg.define(r#\"^{src}$\"#, |ctx, args, table| {{\n    panic!(\"pending: implement this step\");\n}});"
    )
}

// --- Execution --------------------------------------------------------------

fn panic_msg(e: Box<dyn Any + Send>) -> String {
    if let Some(s) = e.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = e.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// Run a flat list of steps against a fresh `world`. Fails on an undefined
/// step or a panicking assertion (the failure message carries the step text
/// and its .feature line, then a `  role: Given|When|Then|unresolved` line after
/// the whole panic message: information only, And/But/* resolved to the nearest
/// earlier primary step in the list). When the step's panic came from
/// `harness::wait_for` / `wait_for_some` / `absent_until` running out of
/// patience, or from `harness::harness_error`, on the step's own thread, a
/// `  cause: patience` or `  cause: harness` line follows the role line. The
/// mark is matched to the failure's message text, so any other failure gets
/// none unless the step caught a marked panic and then panicked with the
/// identical text, which keeps the cause. Deferred cleanup (`ctx.defer`) runs LIFO even when
/// a step failed; the step failure outranks cleanup errors. Exposed so tests
/// and other harnesses can drive it without going through `cargo test`.
/// The ambiguity refusal for a list of steps, or None: the first step
/// matching more than one binding, named together with every matching
/// pattern, so the fix (tighten one pattern until exactly one matches) is
/// derivable from the failure alone. One definition shared by the
/// execute_steps preflight and the registration-time check in the trial
/// builder, so the two can never drift.
fn ambiguity_error<W>(steps: &[Step], reg: &StepRegistry<W>) -> Option<String> {
    for step in steps {
        let matching = reg.matching(&step.text);
        if matching.len() > 1 {
            return Some(format!(
                "Ambiguous step: {}\nmatches {} definitions:\n{}\ntighten the patterns until exactly one matches — the scenario did not execute",
                step.text,
                matching.len(),
                matching
                    .iter()
                    .map(|&i| format!("  {}", reg.defs[i].0.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
    }
    None
}

pub fn execute_steps<W>(steps: &[Step], reg: &StepRegistry<W>, world: W) -> Result<W, String> {
    // Ambiguity preflight, before ANY step runs: a step matching two
    // bindings must fail the scenario without executing it — which binding
    // would have run is silent information, and running "up to the ambiguous
    // step" would leak a partial execution into the world.
    if let Some(e) = ambiguity_error(steps, reg) {
        return Err(e);
    }
    let mut ctx = Ctx::new(world);
    let mut failure: Option<String> = None;
    let mut role: Option<&str> = None;
    for step in steps {
        if is_primary(&step.keyword) {
            role = Some(step.keyword.as_str());
        }
        match reg.find(&step.text) {
            None => {
                failure = Some(format!(
                    "Undefined step: {}\nDefine it with:\n{}",
                    step.text,
                    build_snippet(&step.text)
                ));
                break;
            }
            Some((idx, args)) => {
                let table = step.table.as_ref().map(|t| DataTable::new(t.clone()));
                let f = &reg.defs[idx].1;
                // A stale mark from an earlier step or scenario on this
                // thread must never label this step's failure.
                harness::clear_cause();
                if let Err(e) =
                    catch_unwind(AssertUnwindSafe(|| f(&mut ctx, &args, table.as_ref())))
                {
                    let cause = harness::take_cause(&*e)
                        .map(|c| format!("\n  cause: {}", c.as_str()))
                        .unwrap_or_default();
                    failure = Some(format!(
                        "step `{} {}` (feature line {}) failed: {}\n  role: {}{}",
                        step.keyword,
                        step.text,
                        step.line,
                        panic_msg(e),
                        role.unwrap_or("unresolved"),
                        cause
                    ));
                    break;
                }
            }
        }
    }
    harness::clear_cause();
    let mut deferred = std::mem::take(&mut ctx.deferred);
    while let Some(f) = deferred.pop() {
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| f(&mut ctx.world))) {
            failure.get_or_insert_with(|| format!("cleanup failed: {}", panic_msg(e)));
        }
    }
    match failure {
        Some(f) => Err(f),
        None => Ok(ctx.world),
    }
}

// --- Run manifest -------------------------------------------------------------

/// Serialize a string as a JSON string literal, matching `JSON.stringify`
/// byte-for-byte — the parity contract with the node sibling's manifest
/// writer: `"` and `\` escaped, the five short escapes (\b \t \n \f \r),
/// every other C0 control as lowercase `\u00xx`, and everything else —
/// including non-ASCII — as raw UTF-8. DEL (0x7f) and U+2028/U+2029 stay raw,
/// exactly as JSON.stringify leaves them.
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct ManifestState {
    /// (file, title, status) — sorted at write time. Tuple `Ord` on `String`
    /// is byte order, which for valid UTF-8 IS code-point order — the sort
    /// the parity contract pins (the node sibling implements code-point
    /// comparison explicitly, against JS's native UTF-16 code-unit order).
    rows: Vec<(String, String, &'static str)>,
    /// Wrapped scenario trials whose outcome has not been recorded yet.
    pending: usize,
    /// Set by `done()` once every row source is known (end of `build`).
    registered: bool,
    /// A feature failed to read or parse: the account cannot be complete, so
    /// nothing is ever written — the node sibling reaches the same end by
    /// refusing at load (validate-everything-first); here per-feature parse
    /// failures are failing trials, so the writer disables itself instead.
    disabled: bool,
}

/// The recorder behind `Features::manifest()`: a written account of what ran
/// — every registered scenario as one `{file, title, status}` NDJSON row —
/// so a downstream reader can notice what DIDN'T run. Mirrors the node
/// sibling's `createManifestWriter`; the determinism rules are the parity
/// contract:
///
///  - No timestamps, no durations — the manifest's bytes change only when
///    results change; dating comes from the commit that touches it.
///  - Rows sort by (file, title, status) in code-point order and serialize
///    with fixed key order; `file` is recorded RELATIVE to the manifest
///    file's own directory and `\` normalizes to `/`, so the same run writes
///    the same bytes on every platform, at every checkout path, and however
///    the caller spelled the feature dir — an absolute dir argument must not
///    leak machine paths into committed bytes.
///  - `@skip` / unmet / unbound are recorded at REGISTRATION, never from
///    body execution: gct's ignored trials have live bodies that
///    `--include-ignored` executes, and `@todo` trials run on every
///    invocation — statuses must not depend on run mode (a normal run and an
///    `--include-ignored` run that passes write identical bytes). Only a bound
///    scenario that is not parked records from execution: passed or failed,
///    and with `@todo` todo or failed.
///  - The account is read exactly ONCE, at the end of the supervised copy,
///    after every scenario and every check trial. Only a full run has a
///    recorder that is read (`is_full_run`): a partial account must not
///    overwrite a full one. A red run is read only if a row is `failed`.
///  - The copy writes it whole beside its place, under the pending name; the
///    supervisor moves it in when the copy ended as it said it would
///    (`placing`, `supervise`). A placing that fails has no trial left to
///    fail in: it is one line and exit status 101.
///
/// The node sibling's re-invocation refusal (vitest retry/repeats) has no
/// code here: libtest-mimic invokes each trial closure at most once, so the
/// hazard is structurally unreachable in-process. Its cross-process cousin —
/// nextest's one-test-per-process model — is refused at build time instead
/// (see `Features::build`).
struct ManifestRecorder {
    /// The manifest's path, made absolute when the recorder was made: a step
    /// can change the working folder.
    path: PathBuf,
    /// The manifest as a message names it.
    place: String,
    /// The working folder the recorder was made in: the moment the run builds
    /// its trials. Both paths, the rows' and the manifest's, are resolved from
    /// it.
    cwd: PathBuf,
    /// The manifest file's own directory (`absolute_beside`) — every row's
    /// `file` is recorded relative to here.
    base: PathBuf,
    state: Mutex<ManifestState>,
}

/// The node sibling's `path.resolve`, lexically: absolute against the current
/// directory, `.` dropped, `..` popped (clamped at the root) — WITHOUT
/// touching the filesystem. Symlink resolution would make the manifest's
/// bytes depend on the machine that wrote them.
fn lexical_absolute(p: &Path) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// A given path, made absolute when it is relative to a Windows drive
/// (`C:features`: a drive and no root). Joined to a working folder such a path
/// replaces it, so it would never be resolved (D174). Every other path stays
/// as given. One that the system cannot resolve does too: the call that reads
/// it then says so.
fn off_the_drive(given: PathBuf) -> PathBuf {
    let on_drive = matches!(
        given.components().next(),
        Some(std::path::Component::Prefix(_))
    );
    if !on_drive || given.has_root() {
        return given;
    }
    std::path::absolute(&given).unwrap_or(given)
}

/// `lexical_absolute`, for a path that is then made relative to the working
/// folder `cwd` or to a folder in it. A path GIVEN absolute can lead there by
/// another name: a link on the way (macOS: `/var` is `/private/var`, and the
/// working folder is always the resolved one), or a Windows short name
/// (`RUNNER~1`). Compared as text the two share nothing, and the place becomes
/// a climb to the root and down again. So such a path is written as `cwd` is,
/// from the deepest folder of `cwd` that it passes through; what follows that
/// folder stays as given, a link in it too. A relative path, and one that is
/// in `cwd` as written, touches no file system.
fn absolute_beside(cwd: &Path, p: &Path) -> PathBuf {
    // A relative path is one from `cwd`, whatever the working folder is by now.
    let abs = lexical_absolute(&cwd.join(p));
    if !p.is_absolute() || abs.starts_with(cwd) {
        return abs;
    }
    let real = |folder: &Path| fs::canonicalize(folder).ok();
    let mut passed: Vec<(&Path, PathBuf)> = abs
        .ancestors()
        .filter_map(|folder| Some((folder, real(folder)?)))
        .collect();
    // The first folder of the path wins where a link leads back up.
    passed.reverse();
    // Without the root, which every path passes through.
    for folder in cwd.ancestors().filter(|f| f.parent().is_some()) {
        if abs.starts_with(folder) {
            return abs;
        }
        let Some(folder_is) = real(folder) else {
            continue;
        };
        let same = passed.iter().find(|(_, is)| *is == folder_is);
        if let Some(rest) = same.and_then(|(given, _)| abs.strip_prefix(given).ok()) {
            return folder.join(rest);
        }
    }
    abs
}

/// The node sibling's `path.relative(base, target)` over already-resolved
/// absolute paths: shared prefix dropped, one `..` per remaining base
/// component. Roots that cannot reach each other (Windows drives) fall back
/// to the target as resolved — exactly as node does.
fn relative_to(base: &Path, target: &Path) -> PathBuf {
    let b: Vec<_> = base.components().collect();
    let t: Vec<_> = target.components().collect();
    if b.first() != t.first() {
        return target.to_path_buf();
    }
    let common = b.iter().zip(t.iter()).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &t[common..] {
        out.push(c);
    }
    out
}

/// The place text of a feature file in a refusal: relative to the working
/// directory (cargo runs a test target in its package folder), `/` on every
/// operating system; the file as resolved when it is on another root.
fn place_path(p: &Path) -> String {
    place_path_from(&lexical_absolute(Path::new(".")), p)
}

/// `place_path` as seen from the folder `cwd`.
fn place_path_from(cwd: &Path, p: &Path) -> String {
    place_text_of(&relative_to(cwd, &absolute_beside(cwd, p)))
}

/// The kind of an error, for a digest: the same fault is the same kind in both
/// processes, whatever its words.
fn error_kind(e: &std::io::Error) -> Vec<u8> {
    format!("{:?}", e.kind()).into_bytes()
}

/// Where a placing at `place` would go, also where a folder of the path is not
/// there yet: a link at the manifest is followed as `placing::real_place`
/// follows one, then each part as the system follows it, also through a link
/// that leads nowhere (its target's parts take its place, another link or a
/// `..` among them), and what exists is named as the file system names it. A
/// part that cannot be resolved stays as written; the run's end says why.
/// `place` is absolute and has no `..`.
fn real_ahead(place: &Path) -> PathBuf {
    let place = placing::real_place(place).unwrap_or_else(|_| place.to_path_buf());
    // The parts still to take, the next one last.
    let parts = |path: &Path| -> Vec<std::ffi::OsString> {
        let parts = path.components().rev();
        parts.map(|c| c.as_os_str().to_os_string()).collect()
    };
    let mut ahead = parts(&place);
    let mut real = PathBuf::new();
    // As many links as `placing::real_place` follows: a loop stays as written.
    let mut links = 40;
    while let Some(part) = ahead.pop() {
        match Path::new(&part).components().next() {
            Some(std::path::Component::Normal(_)) => real.push(&part),
            Some(std::path::Component::ParentDir) => {
                real.pop();
                continue;
            }
            Some(std::path::Component::CurDir) | None => continue,
            // A root or a drive: a target that is absolute starts over.
            Some(_) => {
                real.push(&part);
                continue;
            }
        }
        if let Ok(found) = fs::canonicalize(&real) {
            real = found;
        } else if let Ok(target) = fs::read_link(&real) {
            if links > 0 {
                links -= 1;
                real.pop();
                ahead.extend(parts(&target));
            }
        }
    }
    real
}

/// The text of a place path already made relative where it could be.
fn place_text_of(rel: &Path) -> String {
    if rel.is_absolute() {
        // Roots that cannot reach each other (two Windows drives): the path
        // as resolved, with `/` (as `refusal::place_file`).
        // On Unix a backslash is part of a name and stays.
        let text = rel.to_string_lossy();
        return if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text.into_owned()
        };
    }
    // A backslash is a separator only where the operating system says so: on
    // Unix it is part of a file's name and stays (as `refusal::place_file`).
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

impl ManifestRecorder {
    fn new(path: PathBuf) -> Arc<Self> {
        let cwd = lexical_absolute(Path::new("."));
        let base = absolute_beside(&cwd, &path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        Arc::new(Self {
            place: place_path_from(&cwd, &path),
            path: lexical_absolute(&path),
            cwd,
            base,
            state: Mutex::new(ManifestState {
                rows: Vec::new(),
                pending: 0,
                registered: false,
                disabled: false,
            }),
        })
    }

    fn norm(&self, file: &str) -> String {
        relative_to(&self.base, &absolute_beside(&self.cwd, Path::new(file)))
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/")
    }

    /// Record a status known at registration time (@skip / unmet / unbound).
    fn record_static(&self, file: &str, title: &str, status: &'static str) {
        let mut st = self.state.lock().unwrap();
        st.rows.push((self.norm(file), title.to_string(), status));
    }

    /// Reserve a slot for a plain bound scenario trial (called at build).
    fn begin_trial(&self) {
        self.state.lock().unwrap().pending += 1;
    }

    /// Record a wrapped trial's outcome.
    fn finish_trial(&self, file: &str, title: &str, status: &'static str) {
        let mut st = self.state.lock().unwrap();
        st.rows.push((self.norm(file), title.to_string(), status));
        st.pending -= 1;
    }

    /// Every registration has happened.
    fn done(&self) {
        self.state.lock().unwrap().registered = true;
    }

    /// The account cannot be complete (a feature failed to read or parse):
    /// never write.
    fn disable(&self) {
        self.state.lock().unwrap().disabled = true;
    }

    /// Whether this run may still come to owe a manifest: nothing withholds
    /// it so far. Read before the first trial.
    fn enabled(&self) -> bool {
        !self.state.lock().unwrap().disabled && refusal::recorded() == 0
    }

    /// The manifest's text, when the run owes one: every row source known,
    /// every wrapped trial's outcome observed, nothing on record, and a
    /// `failed` row to explain it where a test of this run failed. Read once,
    /// after every scenario and every check trial.
    fn account(&self, failed_tests: u64) -> Account {
        let st = self.state.lock().unwrap();
        // A refusal on record (0.13.0): the run is red and places no
        // manifest; an older one is left exactly as it was (D21, D152).
        if st.disabled || !st.registered || st.pending > 0 || refusal::recorded() > 0 {
            return Account::None;
        }
        // A red run places its manifest only if a row of it reads `failed`
        // (the owner, 2026-12-29): no other row says that the run was red.
        if failed_tests > 0 && !st.rows.iter().any(|(_, _, status)| *status == "failed") {
            return Account::Unexplained;
        }
        let mut rows = st.rows.clone();
        rows.sort();
        // Every account begins with the in-band schema declaration — the
        // file must explain itself to whoever holds it, with no other
        // context. The key names the FORMAT, not the tool: the node sibling
        // writes these exact bytes too. Version bumps ONLY on a change that
        // would mislead a version-1 reader (a new status value is not one; a
        // changed row shape or sort order is). Zero rows still write the
        // declaration line: whatever this writer writes is an account.
        let mut text = String::from("{\"run-manifest\":1}\n");
        for (file, title, status) in &rows {
            text.push_str(&format!(
                "{{\"file\":{},\"title\":{},\"status\":{}}}\n",
                json_string(file),
                json_string(title),
                json_string(status)
            ));
        }
        Account::Whole(text)
    }
}

/// What a run has for its manifest when every trial has ended.
enum Account {
    /// The text to place.
    Whole(String),
    /// Withheld: the run is red and no row reads `failed`. The run says so.
    Unexplained,
    /// Nothing is written, and no line of its own says so.
    None,
}

/// A full run: no name filter, no `--skip`, `--ignored`, `--list` or
/// `--bench` (the owner, 2026-12-29). The one definition: only a full run
/// places a manifest (D134) and judges `unused-need` (D139).
/// `--include-ignored` leaves nothing out.
fn is_full_run(args: &Arguments) -> bool {
    !args.list && !args.ignored && !args.bench && Selection::of(args).is_none()
}

/// One trial as the runner built it, and what it is to the run's account.
struct Planned {
    trial: Trial,
    role: Role,
}

#[derive(Clone, PartialEq, Eq)]
enum Role {
    /// A check of the runner's own: the guards, the refusals of a file.
    Check,
    /// A scenario whose manifest row is known at registration (parked,
    /// unbound), or one of a run that owes no manifest (an undeclared need).
    Scenario,
    /// A scenario this host cannot run (D35): its row is known at
    /// registration too, and the run says why it was not run.
    Unmet(needs::Unmet),
    /// A scenario whose manifest row comes from its execution.
    Recorded,
}

impl Planned {
    fn unmet(&self) -> Option<&needs::Unmet> {
        match &self.role {
            Role::Unmet(unmet) => Some(unmet),
            _ => None,
        }
    }
}

/// What watches the scenarios of a run: a counter every scenario's body
/// bumps, and the supervised copy's reports when this process is one.
#[derive(Clone)]
struct Watch {
    ran: Arc<AtomicUsize>,
    copy: Option<&'static supervise::Copy>,
}

impl Watch {
    fn new(copy: Option<&'static supervise::Copy>) -> Watch {
        Watch {
            ran: Arc::new(AtomicUsize::new(0)),
            copy,
        }
    }

    /// A check trial of the runner's own: `body`, with its failure and its
    /// end reported. Every check trial is made here and nowhere else: the
    /// supervisor counts the ends against the checks that were due
    /// (D176; unit X).
    fn check(
        &self,
        name: impl Into<String>,
        body: impl FnOnce() -> Result<(), Failed> + Send + 'static,
    ) -> Planned {
        let copy = self.copy;
        let name = name.into();
        let reported_as = name.clone();
        let trial = Trial::test(name, move || {
            let Some(copy) = copy else {
                return body();
            };
            // A panic is the harness's to report, as it was; the check has
            // failed and ended all the same.
            let outcome = catch_unwind(AssertUnwindSafe(body));
            // A report that cannot be written ends the process: a check whose
            // failure could not be told is never told to have ended.
            if !matches!(outcome, Ok(Ok(()))) {
                copy.check_failed(&reported_as);
            }
            copy.check_ended();
            outcome.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });
        Planned {
            trial,
            role: Role::Check,
        }
    }

    /// The failing check trial that carries a refusal already on record.
    /// libtest prints the text as the trial fails: the end of the run need
    /// not say it.
    fn refused(&self, name: String, text: String) -> Planned {
        self.check(name, move || {
            refusal::mark_shown(&text);
            Err(Failed::from(text))
        })
    }

    /// A scenario's trial: `body`, with its start and its end reported.
    fn scenario(
        &self,
        name: String,
        body: impl FnOnce() -> Result<(), Failed> + Send + 'static,
    ) -> Trial {
        let watch = self.clone();
        let reported = name.clone();
        Trial::test(name, move || watch.observe(&reported, body))
    }

    fn observe(&self, name: &str, body: impl FnOnce() -> Result<(), Failed>) -> Result<(), Failed> {
        self.ran.fetch_add(1, Ordering::Relaxed);
        let Some(copy) = self.copy else {
            return body();
        };
        let number = copy.start(name);
        // A panic outside the steps (a World's `default`) is the harness's to
        // report, as it was; the scenario has ended all the same.
        let outcome = catch_unwind(AssertUnwindSafe(body));
        copy.ended(number, matches!(outcome, Ok(Ok(()))));
        outcome.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }
}

// --- Guards (pure, so tests can drive them without a runner) -------------------

/// How much of a feature's unbound-step ratchet the `wip` register holds open.
/// Mirrors the node sibling's `WipEntry` shapes: a basename entry is
/// `Wip::Feature`, a `{ feature, scenarios }` entry is `Wip::Scenarios`.
#[derive(Clone, Debug)]
pub enum Wip {
    /// Not listed: every step must bind.
    No,
    /// Whole feature still bootstrapping: unbound steps allowed anywhere —
    /// and required somewhere (a fully bound feature still listed is stale).
    Feature,
    /// Only the named scenarios may have unbound steps, by SOURCE title: a
    /// plain scenario's name, or an outline's pre-substitution title covering
    /// every expanded row. The rest of the feature keeps the full ratchet.
    Scenarios(HashSet<String>),
}

/// The per-feature binding guard: every step must match exactly one definition
/// — no ambiguity, and (unless allowed by `wip`) no unbound steps, because
/// unbound scenarios register as ignored, which `cargo test` reports as GREEN.
/// The failure message includes a paste-ready snippet per missing step.
/// @skip'd scenarios are ratcheted too: skip means "don't run", never "don't
/// bind". The `wip` register itself is ratcheted both ways: an entry whose
/// feature (or scenario) has become fully bound FAILS until removed — an
/// allowlist that could rot silently would hold the ratchet open for nothing —
/// and a scenario title matching nothing FAILS as stranded.
pub fn check_bindings<W>(
    parsed: &ParsedFeature,
    reg: &StepRegistry<W>,
    base: &str,
    wip: &Wip,
) -> Result<(), String> {
    let steps: Vec<&Step> = parsed
        .background
        .iter()
        .chain(parsed.scenarios.iter().flat_map(|s| s.steps.iter()))
        .collect();
    let ambiguous: Vec<String> = steps
        .iter()
        .filter(|s| reg.matching(&s.text).len() > 1)
        .map(|s| format!("\"{}\"", s.text))
        .collect();
    if !ambiguous.is_empty() {
        return Err(format!(
            "steps matching >1 definition: {}",
            ambiguous.join("; ")
        ));
    }
    let unbound = |steps: &[&Step]| -> Vec<String> {
        let mut seen = HashSet::new();
        steps
            .iter()
            .filter(|s| reg.find(&s.text).is_none())
            .map(|s| s.text.clone())
            .filter(|t| seen.insert(t.clone()))
            .collect()
    };
    match wip {
        Wip::Feature => {
            // The staleness half of the ratchet: an allowlist that could rot
            // silently would hold the unbound-step check open for nothing.
            if unbound(&steps).is_empty() {
                return Err(format!(
                    "'{base}' is fully bound — remove its .wip() entry; it now only holds the unbound-step ratchet open"
                ));
            }
        }
        Wip::No => {
            let unresolved = unbound(&steps);
            if !unresolved.is_empty() {
                return Err(format!(
                    "unbound steps would register as ignored (reported green); bind them or mark '{base}' as .wip():\n\n{}",
                    unresolved
                        .iter()
                        .map(|t| format!("// {t}\n{}", build_snippet(t)))
                        .collect::<Vec<_>>()
                        .join("\n\n")
                ));
            }
        }
        Wip::Scenarios(titles) => {
            // Titles are SOURCE titles; expanded scenarios keep their
            // outline's source line — the same resolution duplicate_titles
            // uses, and the duplicate-title rejection is what makes a source
            // title an unambiguous address here.
            let outline_by_line: HashMap<usize, &str> = parsed
                .outlines
                .iter()
                .map(|o| (o.line, o.name.as_str()))
                .collect();
            fn source_title<'a>(by_line: &HashMap<usize, &'a str>, sc: &'a Scenario) -> &'a str {
                by_line.get(&sc.line).copied().unwrap_or(sc.name.as_str())
            }
            let known: HashSet<&str> = parsed
                .scenarios
                .iter()
                .map(|sc| source_title(&outline_by_line, sc))
                .collect();
            let mut unknown: Vec<&String> = titles
                .iter()
                .filter(|t| !known.contains(t.as_str()))
                .collect();
            unknown.sort();
            if !unknown.is_empty() {
                return Err(format!(
                    "wip scenario titles with no matching Scenario/Scenario Outline in '{base}': {}",
                    unknown
                        .iter()
                        .map(|t| format!("'{t}'"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            // Background steps belong to every scenario, so they are enforced
            // exactly as often as an enforced scenario exists to carry them.
            let enforced_steps: Vec<&Step> = parsed
                .scenarios
                .iter()
                .filter(|sc| !titles.contains(source_title(&outline_by_line, sc)))
                .flat_map(|sc| parsed.background.iter().chain(sc.steps.iter()))
                .collect();
            let unresolved = unbound(&enforced_steps);
            if !unresolved.is_empty() {
                return Err(format!(
                    "unbound steps would register as ignored (reported green); bind them or add their scenarios to '{base}''s wip entry:\n\n{}",
                    unresolved
                        .iter()
                        .map(|t| format!("// {t}\n{}", build_snippet(t)))
                        .collect::<Vec<_>>()
                        .join("\n\n")
                ));
            }
            // Per-scenario staleness, same ratchet as the whole-feature form.
            let mut stale: Vec<&String> = titles
                .iter()
                .filter(|t| {
                    parsed
                        .scenarios
                        .iter()
                        .filter(|sc| source_title(&outline_by_line, sc) == t.as_str())
                        .all(|sc| {
                            let steps: Vec<&Step> =
                                parsed.background.iter().chain(sc.steps.iter()).collect();
                            unbound(&steps).is_empty()
                        })
                })
                .collect();
            stale.sort();
            if !stale.is_empty() {
                return Err(format!(
                    "wip scenarios in '{base}' are fully bound — remove them from the wip entry: {}",
                    stale
                        .iter()
                        .map(|t| format!("'{t}'"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
    }
    Ok(())
}

/// The feature files of one folder as the checks that span files read them
/// (the names that collide, the need tags): every file read and parsed once
/// more, in one linear pass, with its place. A file that cannot be read or
/// parsed is left out: its own `parses` trial refuses it.
fn readable_features(files: &[PathBuf]) -> Vec<(String, ParsedFeature)> {
    files
        .iter()
        .filter_map(|path| {
            let text = fs::read_to_string(path).ok()?;
            let parsed = parse_feature(&text, &path.display().to_string()).ok()?;
            Some((place_path(path), parsed))
        })
        .collect()
}

/// Whether `feature_trials` refuses this file, which puts it on record and so
/// makes the run red under every selection: it cannot be read, does not parse,
/// or holds a named refusal.
fn is_refused_on_record(path: &Path, host: &needs::Host) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return true;
    };
    let file = path.display().to_string();
    let Ok(text) = characters::decode(&bytes) else {
        return true;
    };
    characters::invisible_refusal(text, &file).is_some()
        || match parse_feature(text, &file) {
            Ok(parsed) => host.refused_file(&parsed).is_some(),
            Err(_) => true,
        }
}

/// The cross-file name check of one folder (see `names`).
fn name_collision(readable: &[(String, ParsedFeature)]) -> Option<names::Collision> {
    let facts = readable
        .iter()
        .map(|(file, parsed)| names::NameFacts {
            file: file.clone(),
            tests: parsed
                .scenarios
                .iter()
                .map(|sc| names::TestFacts {
                    title: sc.name.clone(),
                    name: format!("{} :: {}", parsed.feature, sc.name),
                    line: sc.line,
                })
                .collect(),
            feature: parsed.feature.clone(),
            feature_line: parsed.feature_line,
        })
        .collect();
    names::collision(facts)
}

// --- High-level runner --------------------------------------------------------

/// The one failing check trial of a file that gives no scenario: a named
/// refusal of 0.13.0, or a file that cannot be read or does not parse, which
/// keeps its words and has no name (D79). The text is put on record and the
/// manifest writer is turned off.
fn refused_file_trial(
    base: &str,
    recorder: &Option<Arc<ManifestRecorder>>,
    watch: &Watch,
    framed: String,
) -> Vec<Planned> {
    refusal::put_text_on_record(&framed);
    if let Some(r) = recorder {
        r.disable();
    }
    vec![watch.refused(format!("{base} :: parses"), framed)]
}

/// The one check trial of a folder that holds a fault: the refusal is put on
/// record, and the trial carries its text.
fn refused_folder_trial(
    watch: &Watch,
    name: refusal::RefusalName,
    place: &refusal::Place,
    message: &str,
) -> Planned {
    let text = refusal::put_on_record(name, place, message);
    watch.refused(format!("refused: {}", name.as_str()), text)
}

/// The text of `all-unmet` for a folder of which this host can run no
/// scenario and lacks what at least one needs, or None.
fn no_runnable_scenario(dir: &Path, trials: &[Planned]) -> Option<String> {
    let scenarios: Vec<&Planned> = trials.iter().filter(|p| p.role != Role::Check).collect();
    if scenarios.iter().any(|p| !p.trial.has_ignored_flag()) {
        return None;
    }
    let unmet: Vec<&needs::Unmet> = scenarios.iter().filter_map(|p| p.unmet()).collect();
    if unmet.is_empty() {
        return None;
    }
    let dir = dir.display().to_string();
    let rest = scenarios.len() > unmet.len();
    Some(needs::all_unmet(&dir, needs::Under::Nothing, &unmet, rest))
}

fn feature_trials<W: Default + 'static>(
    source: &Source,
    reg: StepRegistry<W>,
    base: &str,
    wip: Wip,
    recorder: Option<Arc<ManifestRecorder>>,
    watch: Watch,
    host: &needs::Host,
) -> Vec<Planned> {
    let path = source.path;
    let file = path.display().to_string();
    let bytes = match fs::read(&source.read) {
        Ok(b) => b,
        // On record, as every fault of a file is: red under every selection,
        // and no manifest, which could not hold this feature's rows.
        Err(e) => {
            let msg = format!("cannot read {file}: {e}");
            return refused_file_trial(base, &recorder, &watch, msg);
        }
    };
    // 0.13.0: a fault in the file's bytes or characters fails this file's own
    // check trial with the framed text, is on record (so the run places no
    // manifest and an older one stays: D21, D152), and leaves the other files
    // running. Narrowest reading for Rust of D61 (one refusal per run); map
    // question 10.
    let shown = source.shown.clone();
    let text = match characters::decode(&bytes) {
        Ok(t) => t,
        Err(bad) => {
            let framed = characters::not_utf8_refusal(&bad, &shown);
            return refused_file_trial(base, &recorder, &watch, framed);
        }
    };
    if let Some((_, framed)) = characters::invisible_refusal(text, &shown) {
        return refused_file_trial(base, &recorder, &watch, framed);
    }
    let parsed = match parse_feature(text, &file) {
        Ok(p) => p,
        // A near miss of a need tag is a named refusal of the file, as a
        // refused character is: framed with the file's place, on record.
        Err(GherkinSyntaxError {
            rule: "near-miss-need-tag",
            message,
            ..
        }) => {
            let framed = match message.strip_prefix(&file) {
                Some(rest) => format!("{shown}{rest}"),
                None => message,
            };
            return refused_file_trial(base, &recorder, &watch, framed);
        }
        Err(e) => return refused_file_trial(base, &recorder, &watch, e.to_string()),
    };
    // The near misses that only a declaration makes one (`@needs-<n>`,
    // `@requires:<n>`) refuse the whole file too (D144).
    if let Some((line, fault)) = host.refused_file(&parsed) {
        let place = refusal::Place::Line {
            file: shown,
            line: line as u32,
        };
        let framed = refusal::frame_text(fault.name, &place, &fault.message);
        return refused_file_trial(base, &recorder, &watch, framed);
    }
    let reg = Arc::new(reg);
    let parsed = Arc::new(parsed);
    let mut trials = Vec::new();

    // Binding guard (ambiguity always; unbound-step ratchet unless wip).
    {
        let parsed = Arc::clone(&parsed);
        let reg = Arc::clone(&reg);
        let base = base.to_string();
        let mode = match &wip {
            Wip::Feature => "unambiguous",
            Wip::Scenarios(_) => "complete outside wip and unambiguous",
            Wip::No => "complete and unambiguous",
        };
        trials.push(watch.check(
            format!("{base} :: step definitions are {mode}"),
            move || check_bindings(&parsed, &reg, &base, &wip).map_err(Failed::from),
        ));
    }

    // @only would silently deselect everything else in cucumber-land; here it
    // has no `cargo test` analog, so it is rejected loudly instead of ignored.
    if parsed
        .scenarios
        .iter()
        .any(|s| s.tags.iter().any(|t| t == "@only"))
    {
        let msg = format!(
            "{file}: @only is not supported; run one scenario with `cargo test -- '<name substring>'`"
        );
        trials.push(
            watch.check(format!("{base} :: @only is not supported"), move || {
                Err(Failed::from(msg))
            }),
        );
    }

    // Duplicate titles are rejected the same way as @only, and for the same
    // reason: the @only rejection prescribes focusing one scenario by name
    // filter, and a duplicated title silently breaks that prescription — the
    // filter matches every copy, and two outlines sharing a title expand to
    // byte-identical trial names. Rejection is additive: every scenario below
    // still registers and runs; nothing narrows. (Mirrors the node sibling;
    // trial-failure text is runner-specific and not parity-compared.)
    let dupes = duplicate_titles(&parsed);
    if !dupes.is_empty() {
        let list = dupes
            .iter()
            .map(|d| format!("\"{}\" (lines {} and {})", d.title, d.first_line, d.line))
            .collect::<Vec<_>>()
            .join("; ");
        let msg = format!(
            "{file}: duplicate scenario title(s): {list} — the title is how one scenario is focused (`cargo test -- '<name substring>'`) and how failures are reported; rename the copies apart"
        );
        trials.push(watch.check(
            format!("{base} :: scenario titles must be unique"),
            move || Err(Failed::from(msg)),
        ));
    }

    // A definition no scenario consumes is dead code in the step layer — the
    // wip ratchet's dual: wip catches scenarios without definitions; this
    // catches definitions without scenarios (mirrors the node sibling, its
    // gh#5). Counting is an explicit pass of its own over EVERY scenario —
    // @skip'd, @todo'd, and wip-held rows included — at build time, which no
    // run-time filter can skip; it must never ride along inside the
    // unbound-step preflight (an early-exit rewrite there would silently
    // stop counting for wip-held rows). A definition matched by an ambiguous
    // step still counts as consumed: ambiguity carries its own refusal, and
    // the remedy here must stay unique — delete the definition, or write the
    // scenario it serves. (Trial-failure text is runner-specific and not
    // parity-compared, per the duplicate-titles precedent.)
    {
        let mut consumed = vec![false; reg.defs.len()];
        for sc in &parsed.scenarios {
            for step in parsed.background.iter().chain(sc.steps.iter()) {
                for (i, (re, _, _)) in reg.defs.iter().enumerate() {
                    if re.is_match(&step.text) {
                        consumed[i] = true;
                    }
                }
            }
        }
        let unused: Vec<&str> = reg
            .defs
            .iter()
            .enumerate()
            .filter(|(i, _)| !consumed[*i])
            .map(|(_, (re, _, _))| re.as_str())
            .collect();
        if !unused.is_empty() {
            let msg = format!(
                "{file}: unused step definition(s) registered by the \"{base}\" definer: {} — matched by no scenario step; delete the definition, or restore the scenario meant to consume it (a spec-first consumer can be held in the wip register while the code catches up)",
                unused.join("; ")
            );
            trials.push(watch.check(
                format!("{base} :: every definition has a consumer"),
                move || Err(Failed::from(msg)),
            ));
        }
    }

    for sc in &parsed.scenarios {
        let title = format!("{} :: {}", parsed.feature, sc.name);
        let steps: Vec<Step> = parsed
            .background
            .iter()
            .chain(sc.steps.iter())
            .cloned()
            .collect();
        // Unbound scenario: registered but ignored (never silently green — the
        // binding guard above fails the suite unless this feature is wip). The
        // placeholder body FAILS with its reason: an Ok(()) body would pass
        // vacuously under `cargo test -- --include-ignored`, the exact
        // false green this crate exists to prevent.
        let missing: Vec<&str> = steps
            .iter()
            .filter(|s| reg.find(&s.text).is_none())
            .map(|s| s.text.as_str())
            .collect();
        if !missing.is_empty() {
            let reason = format!(
                "{} undefined step(s); first: \"{}\"",
                missing.len(),
                missing[0]
            );
            if let Some(r) = &recorder {
                r.record_static(&file, &sc.name, "unbound");
            }
            trials.push(Planned {
                trial: watch
                    .scenario(title, move || Err(Failed::from(reason)))
                    .with_kind("unbound")
                    .with_ignored_flag(true),
                role: Role::Scenario,
            });
            continue;
        }
        // Ambiguity is a BINDING defect, so it is detected at registration
        // and outranks the tags below: @skip must not park it (skip means
        // "don't run", never "don't bind" — the same precedence the unbound
        // check above applies), and @todo must not wear it as declared debt
        // (the inversion would print a binding defect as an expected
        // failure). The refusal is a plain failing trial either way.
        if let Some(amb) = ambiguity_error(&steps, &reg) {
            if let Some(r) = &recorder {
                r.begin_trial();
            }
            let r = recorder.clone();
            let file2 = file.clone();
            let scenario_name = sc.name.clone();
            trials.push(Planned {
                trial: watch.scenario(title, move || {
                    if let Some(r) = &r {
                        r.finish_trial(&file2, &scenario_name, "failed");
                    }
                    Err(Failed::from(amb))
                }),
                role: Role::Recorded,
            });
            continue;
        }
        // A tag that names a need nobody declared here (D36, D139): whether
        // this host can run the scenario is not known, so its body never runs
        // and its trial fails. The refusal is on record, said once by its own
        // check trial (`Features::build`), and withholds the manifest.
        if let Some(why) = host.undeclared_by(&sc.tags, &shown, sc.line) {
            trials.push(Planned {
                trial: watch.scenario(title, move || Err(Failed::from(why))),
                role: Role::Scenario,
            });
            continue;
        }
        // A scenario this host cannot run (D35, D49): after the two binding
        // checks above, so its sentences must have step code here too (D38),
        // and before the other tags (D51). Ignored, and the body never runs
        // its steps: under `--ignored` and `--include-ignored` it fails under
        // the name `unmet-scenario`, as an unbound scenario fails. DECIDED IN UNIT G, for
        // review (map question 3, the narrowest reading): the need forbids
        // running them on this host, and an Ok(()) would pass vacuously.
        let lacked = host.lacked_by(&sc.tags);
        if !lacked.is_empty() {
            if let Some(r) = &recorder {
                r.record_static(&file, &sc.name, "unmet");
            }
            let unmet = needs::Unmet::new(&shown, sc.line, &title, &lacked);
            let red = unmet.red.clone();
            trials.push(Planned {
                trial: watch
                    .scenario(title, move || Err(Failed::from(red)))
                    .with_kind("unmet")
                    .with_ignored_flag(true),
                role: Role::Unmet(unmet),
            });
            continue;
        }
        // The @skip status comes from the TAG, never the body — a parked
        // @skip body still runs under `--include-ignored`, and a status that
        // varied by run mode would break the bytes-follow-results rule.
        // (@todo records from execution — see the trial arms below.) See
        // ManifestRecorder.
        if sc.tags.iter().any(|t| t == "@skip") {
            if let Some(r) = &recorder {
                r.record_static(&file, &sc.name, "skipped");
            }
            let reg = Arc::clone(&reg);
            trials.push(Planned {
                trial: watch
                    .scenario(title, move || {
                        execute_steps(&steps, &reg, W::default())
                            .map(|_| ())
                            .map_err(Failed::from)
                    })
                    .with_kind("skip")
                    .with_ignored_flag(true),
                role: Role::Scenario,
            });
            continue;
        }
        let todo = sc.tags.iter().any(|t| t == "@todo");
        let reg = Arc::clone(&reg);
        let file = file.clone();
        let trial_title = title.clone();
        // Plain bound scenarios AND @todo trials record from execution — the
        // inversion runs the @todo body on every run, so its row is
        // deterministic: 'todo' while the declared debt still fails, and
        // 'failed' when the tag has gone stale, so a red run's account
        // explains itself (ratified 2026-08-03, owner queue; lockstep with
        // the node sibling's wrap mapping). The slot is reserved at build.
        let trial_recorder = recorder.clone();
        if let Some(r) = &trial_recorder {
            r.begin_trial();
        }
        let scenario_name = sc.name.clone();
        let mut trial = watch.scenario(title, move || {
            match execute_steps(&steps, &reg, W::default()) {
                // The stale half of the @todo inversion, checked FIRST: the
                // run that would silently turn a declared expected-fail
                // green goes red instead, naming the tag — and the row is
                // the failure the account must explain, never a green-
                // looking declaration.
                Ok(_) if todo => {
                    if let Some(r) = &trial_recorder {
                        r.finish_trial(&file, &scenario_name, "failed");
                    }
                    Err(Failed::from(format!(
                        "{file}: @todo scenario \"{scenario_name}\" now passes — the tag is stale; remove @todo so the scenario gates the run"
                    )))
                }
                Ok(_) => {
                    if let Some(r) = &trial_recorder {
                        r.finish_trial(&file, &scenario_name, "passed");
                    }
                    Ok(())
                }
                Err(e) if todo => {
                    let first = e.lines().next().unwrap_or("");
                    refusal::say_line(&format!("@todo \"{trial_title}\" fails as declared — gating nothing until it passes: {first}"));
                    if let Some(r) = &trial_recorder {
                        r.finish_trial(&file, &scenario_name, "todo");
                    }
                    Ok(())
                }
                Err(e) => {
                    if let Some(r) = &trial_recorder {
                        r.finish_trial(&file, &scenario_name, "failed");
                    }
                    Err(Failed::from(format!("{e}\n  in {file}")))
                }
            }
        });
        if todo {
            trial = trial.with_kind("todo");
        }
        trials.push(Planned {
            trial,
            role: Role::Recorded,
        });
    }
    trials
}

/// One feature file: as the runner found it, which is what a message names, its
/// place text, and where it is read. All three are taken from the folder of the
/// build, so a definer that changes the working folder changes none of them.
struct Source<'a> {
    path: &'a Path,
    shown: String,
    read: PathBuf,
}

type EntryBuilder = Box<
    dyn FnOnce(&Source, Wip, Option<Arc<ManifestRecorder>>, Watch, &needs::Host) -> Vec<Planned>,
>;

/// Discover and run every *.feature in a directory, each against its OWN
/// scoped registry and typed World. Guards registered alongside the scenarios:
///
///  - every `.feature(base, definer)` — and every `.wip()`/`.wip_scenarios()`
///    entry — must name an existing feature file (a renamed feature can't
///    silently strand its steps, or its allowlist entry);
///  - within each feature, every step must match exactly one definition — no
///    ambiguity, and (unless allowed by `.wip(base)` or
///    `.wip_scenarios(base, titles)`) no unbound steps. The failure message
///    includes a paste-ready snippet per missing step;
///  - the wip register itself is ratcheted: an entry whose feature (or
///    scenario) has become fully bound FAILS until the entry is removed — an
///    allowlist that could rot silently would hold the ratchet open for
///    nothing;
///  - a scenario that some hosts cannot run carries `@needs:<name>`, and each
///    such need is declared here (`need`): one used and not declared, or
///    declared and not used, turns the run red.
///
/// ```no_run
/// // tests/features.rs   (Cargo.toml: [[test]] name = "features", harness = false)
/// use gherkin_cargo_test::{Features, StepRegistry};
///
/// #[derive(Default)]
/// struct Counter { count: i64 }
///
/// fn counter_steps(reg: &mut StepRegistry<Counter>) {
///     reg.define(r"^a counter at (\d+)$", |ctx, args, _| {
///         ctx.world.count = args[0].parse().unwrap();
///     });
/// }
///
/// fn main() {
///     Features::new("features")
///         .feature("counter", counter_steps)
///         .run()
/// }
/// ```
pub struct Features {
    dir: PathBuf,
    entries: Vec<(String, EntryBuilder)>,
    wip: HashSet<String>,
    wip_scenarios: HashMap<String, HashSet<String>>,
    manifest: Option<PathBuf>,
    needs: Vec<needs::Need>,
    every_need_met: bool,
}

impl Features {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            entries: Vec::new(),
            wip: HashSet::new(),
            wip_scenarios: HashMap::new(),
            manifest: None,
            needs: Vec::new(),
            every_need_met: false,
        }
    }

    /// Opt into the run manifest: a committed record of what ran, one sorted
    /// `{file, title, status}` NDJSON row per registered scenario, written
    /// only when the full run has been observed — so a downstream reader can
    /// notice what DIDN'T run. See `ManifestRecorder` for the format and
    /// determinism rules (the parity contract with the node sibling's
    /// `runFeatures(..., { manifest })`).
    ///
    /// Only `run()` writes it. It is written whole under a pending name
    /// beside its place (`<file name>.pending`) and moved in at the end of the
    /// run, so a reader finds the whole older file or the whole new one. A full
    /// run that asked for a manifest and that something ends before it is
    /// placed is red. Only a full run places it: no name filter, no `--skip`,
    /// `--ignored`, `--list` or `--bench`. A red run places it only if a row
    /// reads `failed`.
    ///
    /// One manifest per runner — one per feature directory. The path's
    /// directory must exist (the writer never creates directories — a write
    /// failure is loud). Under cargo-nextest the manifest is refused loudly
    /// at build time: nextest runs one test per process, so no process ever
    /// observes the full run.
    ///
    /// Panics on an empty path — `""` must not silently mean "no manifest"
    /// (mirrors the node sibling's load-time TypeError).
    pub fn manifest(mut self, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        assert!(
            !path.as_os_str().is_empty(),
            "manifest path must be a non-empty file path — \"\" must not silently mean \"no manifest\""
        );
        self.manifest = Some(path);
        self
    }

    /// Bind a feature basename to its step definer. The definer runs against a
    /// fresh registry typed to this feature's own World.
    pub fn feature<W: Default + 'static>(
        mut self,
        base: &str,
        definer: impl FnOnce(&mut StepRegistry<W>) + 'static,
    ) -> Self {
        assert!(
            !self.entries.iter().any(|(b, _)| b == base),
            "duplicate definer for feature '{base}'"
        );
        let base_owned = base.to_string();
        self.entries.push((
            base.to_string(),
            Box::new(move |source, wip, recorder, watch, host| {
                let mut reg = StepRegistry::new();
                // The frame's boundary: a refusal raised while the definer
                // ran stops the test target here, before any trial is built,
                // whether the definer let the panic through or caught it
                // (`catch_unwind`, a thread nobody joined): the refusal is on
                // record either way. Map question 9, the narrowest choice
                // (decided in unit A): it arrives as an invalid pattern does,
                // a loud stop before any scenario runs.
                let before = refusal::recorded();
                let outcome = catch_unwind(AssertUnwindSafe(|| definer(&mut reg)));
                refusal::stop_if_recorded_since(before);
                if let Err(panic) = outcome {
                    std::panic::resume_unwind(panic);
                }
                feature_trials(source, reg, &base_owned, wip, recorder, watch, host)
            }),
        ));
        self
    }

    /// Mark a whole feature as work-in-progress: unbound steps are allowed
    /// (its scenarios register as ignored instead of failing the binding
    /// guard). Ratcheted against rot: a fully bound feature still listed
    /// FAILS the binding guard until the entry is removed. Panics if the
    /// feature already has a `.wip_scenarios()` entry — the whole-feature
    /// entry would silently swallow the scenario list (mirrors the node
    /// sibling's load-time TypeError).
    pub fn wip(mut self, base: &str) -> Self {
        assert!(
            !self.wip_scenarios.contains_key(base),
            "'{base}' is in wip both as a whole feature and per-scenario — the whole-feature \
             entry would silently swallow the scenario list; keep exactly one of the two"
        );
        self.wip.insert(base.to_string());
        self
    }

    /// Mark specific scenarios of a feature as work-in-progress, by SOURCE
    /// title (an outline's pre-substitution title covers every expanded row):
    /// only their unbound steps are allowed; every other scenario in the
    /// feature keeps the full can't-silently-lose-a-binding ratchet.
    ///
    /// Scenario wip means "expected-unbound", never "skip": a listed scenario
    /// whose steps all happen to be bound runs normally — and trips the
    /// staleness guard until its entry is removed. Titles matching no
    /// Scenario/Scenario Outline fail the guard as stranded.
    ///
    /// Panics on an empty title list (it claims nothing) or if the feature is
    /// already `.wip()` whole — mirrors the node sibling's load-time
    /// TypeError.
    pub fn wip_scenarios(
        mut self,
        base: &str,
        titles: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        assert!(
            !self.wip.contains(base),
            "'{base}' is in wip both as a whole feature and per-scenario — the whole-feature \
             entry would silently swallow the scenario list; keep exactly one of the two"
        );
        let titles: Vec<String> = titles.into_iter().map(Into::into).collect();
        assert!(
            !titles.is_empty(),
            "wip_scenarios('{base}', …) with no titles claims nothing — list the pending scenarios"
        );
        self.wip_scenarios
            .entry(base.to_string())
            .or_default()
            .extend(titles);
        self
    }

    /// Declare a need: something a scenario needs of the host it runs on, and
    /// that some hosts lack. A scenario says it needs it with the tag
    /// `@needs:<name>` (on a feature or an outline, every scenario or row).
    ///
    /// ```no_run
    /// # use gherkin_cargo_test::Features;
    /// # use std::process::Command;
    /// Features::new("features")
    ///     .need(
    ///         "sandbox",
    ///         "These scenarios start a sandbox, and this host cannot make one.",
    ///         || Command::new("bwrap").arg("--version").output().is_ok_and(|o| o.status.success()),
    ///     )
    ///     .run()
    /// ```
    ///
    /// `name` is lowercase letters, digits and hyphens and begins with a
    /// letter. `explanation` is a sentence (two words or more), written once
    /// here and printed beside each scenario the host cannot run. `check`
    /// answers whether this host has it; it must depend on the host only. It
    /// writes nothing to standard output, which `--list` reads: run a program
    /// with `output()`, not `status()`.
    ///
    /// Where the check answers no, the scenario is not run: its trial is
    /// ignored under the label `[unmet]`, its manifest status is `unmet`, and
    /// the end of the run names it with the needs this host lacks. Its
    /// sentences must have step code all the same, and that step code counts
    /// as used. A run in which this host can run no scenario and lacks what at
    /// least one needs, or a name filter or `--skip` reaches only such
    /// scenarios, is red (`all-unmet`) and places no manifest.
    ///
    /// Red as well: a tag that names a need not declared here
    /// (`undeclared-need`, in every run); a need declared here that no
    /// scenario of the directory is tagged with (`unused-need`, in a full run
    /// only: no name filter, no `--skip`, `--ignored`, `--list` or
    /// `--bench`); a check that panics (`undecided-need`).
    ///
    /// The check runs once for each run, before any scenario, and not at all
    /// when no scenario of the directory is tagged with the need, unless
    /// `every_need_met` asks for every answer. `--list` runs it too: the
    /// listing shows the label. Under cargo-nextest every test is a process,
    /// so it runs once in each. Nothing puts a time limit on it.
    ///
    /// Panics, with the refusal on record, on a name a tag cannot spell
    /// (`invalid-need-name`), an explanation of fewer than two words
    /// (`unexplained-need`), and a need declared a second time
    /// (`duplicate-need`): in this directory, or anywhere else in the process
    /// from another place or with another explanation.
    #[track_caller]
    pub fn need(
        mut self,
        name: &str,
        explanation: &str,
        check: impl Fn() -> bool + 'static,
    ) -> Self {
        let need = needs::declare(name, explanation, Box::new(check), &self.needs);
        self.needs.push(need);
        self
    }

    /// Say that this host is expected to have everything its scenarios need:
    /// a declared need whose check answers no then turns the run red
    /// (`host-lacks-need`, naming the declaration) and no scenario runs,
    /// instead of leaving that need's scenarios unrun. For the one host, such
    /// as a CI job, on which every scenario must run. Without a declared need
    /// it changes nothing. One refusal is said for a run: a fault of a tag or
    /// of a feature file that is refused comes first, and the run then goes on
    /// as for that fault alone, red.
    pub fn every_need_met(mut self) -> Self {
        self.every_need_met = true;
        self
    }

    /// Set the project's default patience factor: every
    /// `harness::patience` limit (and so every `harness::wait_for`) is
    /// `base × this × the machine's ABDD_TIME_SCALE`. Absence windows
    /// (`harness::absence_window`) do not use it. Process-wide.
    ///
    /// Panics unless `factor` is a number from 0.01 to 1000 (the message
    /// names `patience_default`, the value and the range), and when set a
    /// second time in one process to a different value (the same value again
    /// is fine).
    pub fn patience_default(self, factor: f64) -> Self {
        harness::set_project_default(factor);
        self
    }

    /// Both paths of the call `off_the_drive`: done once, by each of the two
    /// callers of `build`, before anything reads them. DECIDED BY THE BUILDER
    /// OF UNIT S, for review: messages then show such a folder, its feature
    /// files and (under cargo-nextest) such a manifest as whole paths, where
    /// D174 says that a message prints a path as before.
    fn off_the_drives(mut self) -> Self {
        self.dir = off_the_drive(self.dir);
        self.manifest = self.manifest.map(off_the_drive);
        self
    }

    /// What this call is about to run, as three digests, in the order of
    /// `supervise::PARTS`: the feature files (their names and bytes), the
    /// manifest's real place, and the names given. Each process works them out
    /// from the call as it stands in it, before any scenario, and the copy
    /// runs nothing where one differs. No time is compared, no answer of a
    /// need's check, and no value held by a definer, a step or a check.
    fn about_to_run(&self) -> [String; 3] {
        let digest = |words: &[Vec<u8>]| {
            let mut text = Vec::new();
            for word in words {
                // The length first: no word can pass for two.
                text.extend_from_slice(&(word.len() as u64).to_le_bytes());
                text.extend_from_slice(word);
            }
            sha256::hex(&text)
        };
        let bytes = |word: &[u8]| word.to_vec();
        let mut files = Vec::new();
        match fs::read_dir(off_the_drive(self.dir.clone())) {
            Ok(listing) => {
                let mut paths: Vec<PathBuf> = listing
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == "feature"))
                    .collect();
                paths.sort();
                for path in paths {
                    // The file's name alone: a folder of each process's own
                    // with the same files is no difference.
                    let name = path.file_name().unwrap_or_default();
                    files.push(bytes(name.as_encoded_bytes()));
                    // A pipe or a device is not read: it could hold the
                    // first process before the refusals of the start, or
                    // never end. A folder of such a name is read, for the
                    // kind of its error.
                    if fs::metadata(&path).is_ok_and(|m| !m.is_file() && !m.is_dir()) {
                        files.push(bytes(b"not a file"));
                        continue;
                    }
                    match fs::read(&path) {
                        Ok(text) => files.extend([bytes(b"read"), bytes(&text)]),
                        Err(e) => files.extend([bytes(b"not read"), error_kind(&e)]),
                    }
                }
            }
            // The build says it; here both processes must only agree.
            Err(e) => files.extend([bytes(b"no folder"), error_kind(&e)]),
        }

        let manifest: Vec<Vec<u8>> = self
            .manifest
            .iter()
            .map(|given| {
                let path = lexical_absolute(&off_the_drive(given.clone()));
                let real = real_ahead(&path);
                bytes(real.as_os_str().as_encoded_bytes())
            })
            .collect();

        // Sorted: a `main` may give the same names in another order in each
        // process (from a `HashMap`, say), and runs the same thing.
        let mut given: Vec<[&str; 3]> = Vec::new();
        given.extend(self.entries.iter().map(|(b, _)| ["feature", b, ""]));
        given.extend(self.wip.iter().map(|b| ["wip", b, ""]));
        for (base, titles) in &self.wip_scenarios {
            given.extend(titles.iter().map(|t| ["wip_scenarios", base, t]));
        }
        given.extend(self.needs.iter().map(|n| ["need", &n.name, &n.explanation]));
        if self.every_need_met {
            given.push(["every_need_met", "", ""]);
        }
        given.sort_unstable();
        let names: Vec<Vec<u8>> = given.concat().iter().map(|w| bytes(w.as_bytes())).collect();

        [digest(&files), digest(&manifest), digest(&names)]
    }

    /// The trials, with what watches each SCENARIO trial when its body
    /// runs (a counter, and the supervised copy's reports), and the manifest's
    /// recorder when this process is a supervised copy that was asked for one.
    /// The runner's own check trials (the orphan guard, the binding
    /// guard, the @only / duplicate-title / unused-definition refusals, the
    /// manifest's) never touch it — which is how the run tells "a scenario
    /// ran" from "only the runner's checks ran" without parsing a trial name.
    ///
    /// `args` are the run's arguments, None for a caller that has none (it
    /// gets the trials of a full run).
    fn build(
        self,
        watch: &Watch,
        args: Option<&Arguments>,
    ) -> (Vec<Planned>, Option<Arc<ManifestRecorder>>) {
        let only = |check: Planned| (vec![check], None);
        // A fault of the directory is a check of the runner's own: its
        // failure is reported as every other's is. It is on record, so the
        // run is red also where a selection leaves the check out, and under
        // `--list`. It keeps its words and has no name (D79).
        let fault = |title: &str, msg: String| {
            refusal::put_text_on_record(&msg);
            only(watch.refused(title.to_string(), msg))
        };
        // A refusal already on record in this process (raised by code that
        // caught it, outside any definer) stops this run too.
        refusal::stop_if_recorded_since(0);
        let mut trials = Vec::new();
        // The folder a relative feature folder is one of, taken once: a definer
        // can change the working folder, and the files are read after it.
        let cwd = lexical_absolute(Path::new("."));
        let mut files: Vec<PathBuf> = match fs::read_dir(&self.dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "feature"))
                .collect(),
            Err(e) => {
                // A missing directory is refused BY NAME — a raw io error
                // names the OS's complaint, not the fix. Other read errors
                // (permissions, a file where a directory should be) keep the
                // OS detail. A failing trial and the record, not a panic.
                let (title, msg) = match e.kind() {
                    std::io::ErrorKind::NotFound => (
                        "the feature directory is missing",
                        format!(
                            "feature directory {:?} does not exist — nothing was enforced; point the runner at the directory holding the .feature files",
                            self.dir.display().to_string()
                        ),
                    ),
                    std::io::ErrorKind::NotADirectory => (
                        "the feature path is not a directory",
                        format!(
                            "{:?} is not a directory — nothing was enforced; point the runner at the directory holding the .feature files, not at a file",
                            self.dir.display().to_string()
                        ),
                    ),
                    _ => (
                        "the feature directory is unreadable",
                        format!("cannot read feature dir {}: {e}", self.dir.display()),
                    ),
                };
                return fault(title, msg);
            }
        };
        files.sort();
        if files.is_empty() {
            // An empty directory would be a silently green zero-scenario run:
            // coverage accounting that quietly enforces nothing, the exact
            // class this runner exists to refuse.
            let msg = format!(
                "no .feature files were found in {:?} — nothing was enforced; add the feature files there, or point the runner at the directory holding them",
                self.dir.display().to_string()
            );
            return fault("the feature directory is empty", msg);
        }

        // Names that collide in this folder (D96, D145): a fault of the
        // folder, known before any scenario runs. ONE failing check trial
        // carries the framed text and is the only trial returned, so no
        // scenario of either file runs; the refusal is on record, so the run
        // places no manifest (an older one stays) and is red whatever a name
        // filter hides (D21, D152). A file that cannot be read or parsed is
        // left to its own `parses` trial; it has no names to compare.
        // Decided by the unit D builder, for review (the contract does not
        // say how a folder's fault arrives): see the hand-over.
        let readable = readable_features(&files);
        if let Some(c) = name_collision(&readable) {
            return only(refused_folder_trial(watch, c.name, &c.place, &c.message));
        }

        // The run manifest requires one process to observe every scenario's
        // outcome; cargo-nextest runs one test per process, so no process
        // ever can — the manifest would silently never be written, exactly
        // the class it exists to expose. Refused the @only way: ONE
        // registered failing trial naming the fix, additive — every scenario
        // below still registers and runs (under nextest, each in its own
        // process, so exactly one test in the suite goes red). Detection is
        // nextest's documented env vars; the honest limit on the label: an
        // unknown process-per-test runner without them falls back to
        // silently-never-written, which write-on-complete at least keeps
        // partial-free.
        let nextest = std::env::var_os("NEXTEST").is_some()
            || std::env::var_os("NEXTEST_EXECUTION_MODE").is_some();
        let recorder = match &self.manifest {
            Some(path) if nextest => {
                let path = path.display().to_string();
                trials.push(watch.check(
                    "run manifest: requires a single-process full run",
                    move || {
                        Err(Failed::from(format!(
                            "the run manifest ({path}) is written only when one process observes \
                             every scenario's outcome; nextest runs one test per process, so no \
                             process ever can. Run the manifest lane under `cargo test` (e.g. \
                             `cargo test --test features`), or drop the .manifest() opt-in for \
                             nextest runs."
                        )))
                    },
                ));
                None
            }
            // Outside a supervised copy nothing is written (see
            // the unsupervised seam), so nothing is recorded.
            Some(path) if watch.copy.is_some() => Some(ManifestRecorder::new(path.clone())),
            _ => None,
        };
        // D132: a file under the pending name that is not the runner's. The
        // run refuses at its start and touches nothing. It arrives as the
        // other faults of a folder do (one failing check trial, no scenario
        // runs, on record): decided in unit EF, as unit D decided for names;
        // the sibling refuses the call at the same moment. A pending name that
        // cannot be read is left to the end of the run, which reads it again.
        if let Some(r) = &recorder {
            if let Ok(real) = placing::real_place(&r.path) {
                if let Ok(placing::Pending::Foreign) = placing::pending_state(&real) {
                    let place = refusal::Place::File(place_path(&placing::pending_path(&real)));
                    return only(refused_folder_trial(
                        watch,
                        refusal::RefusalName::ForeignPendingFile,
                        &place,
                        supervise::FOREIGN_PENDING,
                    ));
                }
            }
        }
        // Host needs: what this host has, asked once. A check that gives no
        // answer, or two, is a fault of the declarations of this folder, as is
        // a no on a host said to have everything: one failing check trial, no scenario
        // runs, on record (as the sibling, which refuses the call at load).
        // Decided in unit G, for review: see the hand-over.
        let tags: Vec<needs::FileTags> = readable
            .iter()
            .map(|(file, parsed)| needs::FileTags {
                file: file.clone(),
                parsed,
            })
            .collect();
        let host = match needs::Host::judge(
            self.dir.display().to_string(),
            self.needs,
            self.every_need_met,
            &tags,
        ) {
            Ok(host) => host,
            Err(f) => return only(refused_folder_trial(watch, f.name, &f.place, &f.message)),
        };
        // D77: a host said to have everything that lacks a need. A fault of a
        // tag or of a file that is put on record is said instead (D61, and
        // the sibling's order), and the run goes on as for that fault alone.
        if self.every_need_met {
            if let Some(f) = host.lacks_a_need() {
                if host.undeclared(&tags).is_none()
                    && !files
                        .iter()
                        .any(|p| is_refused_on_record(&cwd.join(p), &host))
                {
                    return only(refused_folder_trial(watch, f.name, &f.place, &f.message));
                }
            }
        }
        // A tag that names a need nobody declared: red in every run (D139),
        // so on record; the scenarios without such a tag still run.
        if let Some(f) = host.undeclared(&tags) {
            trials.push(refused_folder_trial(watch, f.name, &f.place, &f.message));
        }
        // A declared need no tag names: judged in a full run only (D139), and
        // only when every file could be read, for the tag may be in the other.
        let full_run = args.is_none_or(is_full_run);
        if full_run && readable.len() == files.len() {
            if let Some(f) = host.unused(&tags) {
                trials.push(refused_folder_trial(watch, f.name, &f.place, &f.message));
            }
        }
        let bases: Vec<String> = files
            .iter()
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();

        // Orphan guard: a definer — or a wip entry — whose feature file no
        // longer exists. Renaming a feature must not silently strand its
        // steps, nor its allowlist entry.
        let orphaned: Vec<String> = self
            .entries
            .iter()
            .map(|(b, _)| b.clone())
            .filter(|b| !bases.contains(b))
            .collect();
        let mut wip_orphaned: Vec<String> = self
            .wip
            .iter()
            .chain(self.wip_scenarios.keys())
            .filter(|b| !bases.contains(b))
            .cloned()
            .collect();
        wip_orphaned.sort();
        let dir = self.dir.display().to_string();
        trials.push(watch.check(
            "step definers and wip entries map only to existing feature files",
            move || {
                if !orphaned.is_empty() {
                    return Err(Failed::from(format!(
                        "definers with no matching .feature in {dir}: {}",
                        orphaned.join(", ")
                    )));
                }
                if !wip_orphaned.is_empty() {
                    return Err(Failed::from(format!(
                        "wip entries with no matching .feature in {dir}: {}",
                        wip_orphaned.join(", ")
                    )));
                }
                Ok(())
            },
        ));

        let mut entry_map: HashMap<String, EntryBuilder> = self.entries.into_iter().collect();
        let mut wip_scenarios = self.wip_scenarios;
        for (path, base) in files.iter().zip(bases.iter()) {
            let wip = if self.wip.contains(base) {
                Wip::Feature
            } else if let Some(titles) = wip_scenarios.remove(base) {
                Wip::Scenarios(titles)
            } else {
                Wip::No
            };
            // Read and placed from the folder of the build; other messages keep
            // `path` as given.
            let source = Source {
                path,
                shown: place_path_from(&cwd, path),
                read: cwd.join(path),
            };
            match entry_map.remove(base) {
                Some(builder) => trials.extend(builder(
                    &source,
                    wip,
                    recorder.clone(),
                    watch.clone(),
                    &host,
                )),
                // No definer: run against an empty registry — every scenario is
                // unbound (ignored) and the binding guard fails unless wip.
                None => trials.extend(feature_trials::<()>(
                    &source,
                    StepRegistry::new(),
                    base,
                    wip,
                    recorder.clone(),
                    watch.clone(),
                    &host,
                )),
            }
        }
        // This host can run no scenario of the folder (D48), whatever is
        // selected: the run places no manifest (D165), and a check trial says
        // so, which cargo-nextest runs too. `--include-ignored` runs the
        // bodies of the unmet trials, and they fail.
        // Not claimed beside a file that gave no scenarios (unreadable, or
        // refused): what it holds is not known, and it is red by itself.
        let every_file_gave = || {
            readable.len() == files.len()
                && !files
                    .iter()
                    .any(|p| is_refused_on_record(&cwd.join(p), &host))
        };
        if let Some(text) = no_runnable_scenario(&self.dir, &trials).filter(|_| every_file_gave()) {
            if let Some(r) = &recorder {
                r.disable();
            }
            if !args.is_some_and(|a| a.include_ignored) {
                let name = refusal::RefusalName::AllUnmet.as_str();
                let body = move || Err(Failed::from(text));
                trials.push(watch.check(format!("refused: {name}"), body));
            }
        }
        // Every row source is now known. The account is read at the end of
        // the run (`end_of_copy`).
        if let Some(r) = &recorder {
            r.done();
        }
        (trials, recorder)
    }

    /// Run under `cargo test` (in a `harness = false` test target) and exit
    /// with the suite's status.
    ///
    /// Two refusals sit around the run, both about selecting trials:
    ///
    ///  - a SECOND name filter is refused before any trial runs, naming every
    ///    filter in the order given, with exit status 2. The harness takes
    ///    one; left to the argument parser the refusal is a generic usage
    ///    error that reads as a broken command;
    ///  - a selection (a name filter, a `--skip`, or both) under which NO
    ///    SCENARIO ran fails the run with exit status 101, naming what was
    ///    given (the filter guard). libtest's own answer to a mistyped filter is
    ///    `ok. 0 passed` and exit 0 — green, having observed nothing.
    ///
    /// Each scenario this host could not run (`need`) is named at the end, one
    /// line each on stderr. A run in which this host could run no scenario at
    /// all is red, with no selection too. Under `--ignored` or
    /// `--include-ignored` the test of such a scenario fails
    /// (`unmet-scenario`).
    ///
    /// The settings are resolved for every project, whether or not it uses
    /// `harness`. A settings error (`ABDD_TIME_SCALE` not a number from 0.01
    /// to 1000, an `ABDD_MACHINE_ENV` that is relative or names a file that is
    /// malformed on an `ABDD_` line or cannot be read) that the first process
    /// of the run reads stops any project's run
    /// before any trial, with exit status 2: like a second filter, the run as
    /// configured cannot mean anything, and 101 would read as a run that
    /// happened and failed. Without an error, one line on stderr names the
    /// patience factor, its two parts and their sources (see `harness`) when
    /// a project default is set, `ABDD_TIME_SCALE` has a value, or
    /// `ABDD_MACHINE_ENV` names a file, even one that sets nothing. The run
    /// prints nothing new only when no project default is set and neither an
    /// `ABDD_TIME_SCALE` value nor an `ABDD_MACHINE_ENV` is in the environment
    /// (an empty or blank value counts as unset).
    ///
    /// Otherwise the exit status is libtest's, 101 when a trial failed and 0
    /// when none did, except that a refusal or a fault of a file or of the
    /// folder on record, and a manifest that cannot be placed, end the run with
    /// 101 also where no trial failed. How an early end is judged is below.
    ///
    /// THE RUN IS SUPERVISED (0.13.0). The process cargo started runs no
    /// scenario: it starts this same binary again, with the same arguments,
    /// environment and standard streams, and that copy runs the trials. So the
    /// code before `run()` in a target's `main` runs twice, once in each
    /// process. Both must reach `run()` in the same working folder, with the
    /// same feature files (names and text), the same place of the manifest and
    /// the same names given (`.feature`, `.wip`, `.wip_scenarios`, `.need`,
    /// `every_need_met`), or nothing runs (`copy-start-failed`). So let `main`
    /// take every path it uses, and the folder it changes to, from
    /// `env!("CARGO_MANIFEST_DIR")` or from another fixed path, and none from
    /// the working folder. A second relative change that finds no folder fails
    /// in `main` itself instead (`copy-stopped`). A value that `main` takes
    /// for its steps from the working folder before it moves is not compared.
    /// A definer and a step run in the copy only; where one changes the
    /// working folder, give the feature folder and the manifest as paths from
    /// the package folder. The first process then judges how the copy ended:
    ///
    ///  - a copy that cannot start is red and nothing runs
    ///    (`copy-start-failed`). Nothing turns the supervision off;
    ///  - a copy that ended early with another code than 0 keeps that code, and
    ///    one that a signal stopped is red (`copy-stopped`);
    ///  - a copy whose end the system does not tell is red
    ///    (`copy-end-unknown`), and so is one that cannot write its report, or
    ///    whose report the first process cannot read (`copy-report-failed`).
    ///
    /// A second call of `run()` comes before all of this (see below), but for a
    /// copy that cannot start and one whose end the system does not tell; where
    /// the report cannot be read, only a call the first process saw is known.
    ///
    /// Of a copy that something ended with code 0, the first that fits holds:
    ///
    ///  - while a scenario was running, after one failed, or after a check of
    ///    the runner's own failed: red (`early-exit`);
    ///  - in a run that was red already (a refusal, or a fault of the folder or
    ///    of a feature file, is on record and no check has shown it failing, or
    ///    the copy was about to end with another code), or before it had
    ///    counted its trials (`main`, a definer or the check of a need ended
    ///    it): red (`copy-stopped`);
    ///  - before every scenario that was to run had run: red (`early-exit`);
    ///  - before a check trial of the runner's own that the selection lets run
    ///    had ended: red (`early-exit`), also where the run owed a manifest
    ///    (`.manifest()` asked for one, and the run is a full run). A run cut
    ///    with code 0 and not red already, in which a scenario or a check of
    ///    the runner's own was still due, says `early-exit`;
    ///    `unplaced-manifest` is for a run in which only the placing was left;
    ///  - when every such scenario had passed and every such check had ended:
    ///    green, unless the run owed a manifest, which is then not placed
    ///    (`unplaced-manifest`), or no scenario was to run (`copy-stopped`).
    ///
    /// ONE RUN FOR EACH PROCESS. A second call of `run()` in one process is
    /// refused (`second-run`, exit status 101). A call that would have come
    /// after the first run ended is never made, and nothing says so. In the
    /// first process a panic inside `run()` ends the process at once with
    /// status 101, so code of `main` after a `catch_unwind` around `run()`
    /// does not run.
    ///
    /// The copy writes the manifest whole under a pending name beside its
    /// place, and the first process moves it in once the copy has ended as it
    /// said it would.
    #[track_caller]
    pub fn run(self) -> ! {
        let _first = supervise::only_run(std::panic::Location::caller());
        let argv: Vec<String> = std::env::args().skip(1).collect();
        // The supervised copy: its supervisor has read the arguments and the
        // settings, refused what they refuse, and printed the header. The copy
        // reads the settings again when a step first asks for them.
        if let Some(copy) = supervise::this_copy() {
            self.run_as_copy(copy)
        }
        if let Some(refusal) = second_filter_refusal(&argv) {
            refusal::say_line(&refusal);
            std::process::exit(2);
        }
        // Read here for its own refusals and `--help`, which end the process.
        let _ = Arguments::from_args();
        match harness::run_header() {
            Err(e) => {
                refusal::say_own(&format!("settings error, no trial ran: {e}"));
                std::process::exit(2);
            }
            Ok(Some(header)) => refusal::say_line(&header),
            Ok(None) => {}
        }
        // A refusal on record already (raised by the code before the run, and
        // caught there): the run is red, and a copy would only say it again.
        if refusal::recorded() > 0 {
            refusal::say_at_the_end(false);
            std::process::exit(101);
        }
        supervise::supervise(&self.about_to_run())
    }

    /// The run itself, in the supervised copy.
    fn run_as_copy(self, copy: &'static supervise::Copy) -> ! {
        // Before anything is built: a copy in another folder than the first
        // process's reads and writes nothing of it. The supervisor adds no
        // line: the copy ends as it says.
        // The folder is judged first; only then is anything of it read.
        if !copy.in_the_first_folder() || !copy.runs_the_same(&self.about_to_run()) {
            end_of_copy(copy, 101);
        }
        let args = Arguments::from_args();
        // A refusal on record ends the run red, with libtest's code for a
        // failed run, and no unwinding leaves `run()`: a caller's
        // `catch_unwind` around it cannot turn the run green. A refusal that
        // was raised was printed then, by the panic hook; one put on record
        // without a panic (a file's, a folder's) is said by its check trial.
        // At the end the runner says it too, so that a project hook that
        // prints nothing does not leave a red run with no text (the owner,
        // 2026-12-29).
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            self.run_guarded(&args, &Watch::new(Some(copy)))
        }));
        let (report, recorder) = match outcome {
            Ok(done) => done,
            Err(panic) => {
                if refusal::recorded() > 0 {
                    // Said as the last line, whatever a hook printed: a
                    // refusal of a definition is here, and so is one of an
                    // earlier `Features` in this process, whose stop no hook
                    // prints (second-read finding 2.1). Under Rust's own hook
                    // the text of a raised refusal stands twice.
                    refusal::say_at_the_end(false);
                    end_of_copy(copy, 101);
                }
                // A definer's own panic, printed by the hook: the process ends
                // with 101 when nothing catches it.
                copy.finished(101);
                std::panic::resume_unwind(panic)
            }
        };
        // The scenarios this host did not run are named whatever else the run
        // says (D41): no other line of the run does.
        if let (Some(note), false) = (&report.note, args.list) {
            refusal::say_line(note);
        }
        if refusal::recorded() > 0 {
            // Raised during the trials (step code that defined a pattern and
            // caught the refusal): the run is red all the same. Every refusal
            // of a folder or a feature file whose check trial this call did
            // not run (a selection left it out) is printed here, once each,
            // in the order they were put on record (the folder's first, then
            // the files' in their order); it is the same text the unsupervised
            // run puts in its report. With no failed trial of THIS run the end names
            // every refusal on record that no check trial showed, the ones
            // that step code caught too.
            refusal::say_at_the_end(report.conclusion.has_failed());
            end_of_copy(copy, 101);
        }
        // The note about an empty selection stays after the record: with a
        // refusal on record the selection is not the cause (second read, 1.3).
        if let (Some(note), true) = (&report.note, args.list) {
            refusal::say_line(note);
        }
        // libtest's own exit code for a failed run.
        let mut code = if report.conclusion.has_failed() {
            101
        } else {
            0
        };
        if let Some(refusal) = &report.refusal {
            refusal::say_line(refusal);
            code = 101;
        }
        // Every scenario and every check trial has ended: the manifest, if
        // this run owes one, is written whole beside its place. The supervisor
        // moves it in, if the copy then ends with the code it reports here
        // (working assumption 3 of scope/0.13/FIVE-QUESTIONS.md, accepted by
        // the owner and not a ruling).
        if let Some(r) = recorder {
            match r.account(report.conclusion.num_failed) {
                Account::Whole(text) => {
                    if let Err(fault) = copy.write_pending(&r.path, &text) {
                        supervise::say_fault(&r.cwd, &r.place, &fault);
                        code = 101;
                    }
                }
                // Nothing of this run's is beside the manifest's place: no
                // pending file was written.
                Account::Unexplained => supervise::say_withheld(&r.place),
                Account::None => {}
            }
        }
        end_of_copy(copy, code)
    }

    fn run_guarded(
        self,
        args: &Arguments,
        watch: &Watch,
    ) -> (report::RunReport, Option<Arc<ManifestRecorder>>) {
        let this = self.off_the_drives();
        let dir = this.dir.display().to_string();
        let owed = this.manifest.as_deref().map(place_path);
        let (planned, recorder) = this.build(watch, Some(args));
        // A run that is not full has no recorder: nothing is written, and
        // nothing is owed (D134).
        let whole = is_full_run(args);
        let recorder = recorder.filter(|_| whole);
        let will_run = |t: &Trial| !args.list && !args.is_filtered_out(t) && !args.is_ignored(t);
        if let Some(copy) = watch.copy {
            // Nothing withholds the manifest so far.
            let full = recorder.as_ref().is_some_and(|r| r.enabled());
            let to_run = planned
                .iter()
                .filter(|p| p.role != Role::Check && will_run(&p.trial))
                .count();
            // The runner's own check trials that this selection lets run,
            // counted as the scenarios are: a run in which one of them has
            // not ended is not over (D176).
            let checks = planned
                .iter()
                .filter(|p| p.role == Role::Check && will_run(&p.trial))
                .count();
            // A full run whose writer is off, or has none: an early end is
            // still no green run (D134). Where a fault of the folder or of a
            // file is on record, the record alone makes it red.
            let asked = owed.as_deref();
            let (owed, withheld) = (asked.filter(|_| full), asked.filter(|_| whole && !full));
            copy.plan(to_run, checks, owed, withheld);
        }
        let host = HostReport::of(args, &planned, &dir);
        let trials: Vec<Trial> = planned.into_iter().map(|p| p.trial).collect();
        let report = guarded_report(args, watch, trials, &dir, host);
        (report, recorder)
    }
}

/// End the supervised copy with this code, said to its supervisor first.
fn end_of_copy(copy: &supervise::Copy, code: i32) -> ! {
    copy.finished(code);
    std::process::exit(code)
}

/// What a run says about the scenarios this host could not run, read from the
/// planned trials and the selection before anything runs.
struct HostReport {
    /// One line for each such scenario the selection reached and whose body
    /// does not run (a body that runs, under `--ignored`, fails with words of
    /// its own, `error[unmet-scenario]`), with the runner's prefix. None when there is none, and under
    /// `--list`, which runs nothing.
    lines: Option<String>,
    /// The line for a selection that reached scenarios of this kind only.
    only_unmet: Option<String>,
    /// The selection reached a scenario under the name this process holds it
    /// by: one it could leave parked.
    reached_a_scenario: bool,
    /// cargo-nextest asked for a scenario by the name its listing showed, and
    /// this process holds it under another label, so it ran nothing: the check
    /// of a need answered otherwise here than while nextest listed.
    relabelled: bool,
}

/// cargo-nextest runs this process for one trial: its variable and `--exact`.
fn nextest_exact(args: &Arguments) -> bool {
    (std::env::var_os("NEXTEST").is_some() || std::env::var_os("NEXTEST_EXECUTION_MODE").is_some())
        && args.exact
}

/// The scenarios an exact name means when no trial answers to it and it is a
/// label and the name of a scenario, `[unmet]` being the one label or the
/// other. Empty otherwise: a name this process does not hold at all is
/// another directory's.
fn under_another_label<'a>(args: &Arguments, planned: &'a [Planned]) -> Vec<&'a Planned> {
    let asked = args.filter.as_deref().filter(|_| nextest_exact(args));
    let Some((label, name)) = asked
        .and_then(|f| f.strip_prefix('['))
        .and_then(|f| f.split_once("] "))
        .filter(|_| planned.iter().all(|p| args.is_filtered_out(&p.trial)))
    else {
        return Vec::new();
    };
    planned
        .iter()
        .filter(|p| p.role != Role::Check && p.trial.name() == name)
        .filter(|p| label == "unmet" || p.unmet().is_some())
        .collect()
}

impl HostReport {
    fn of(args: &Arguments, planned: &[Planned], dir: &str) -> HostReport {
        let scenarios = planned.iter().filter(|p| p.role != Role::Check).count();
        let mut reached: Vec<&Planned> = planned
            .iter()
            .filter(|p| p.role != Role::Check && !args.is_filtered_out(&p.trial))
            .collect();
        let reached_a_scenario = !reached.is_empty();
        let others = under_another_label(args, planned);
        let relabelled = !others.is_empty();
        reached.extend(others);
        let unmet: Vec<&needs::Unmet> = reached.iter().filter_map(|p| p.unmet()).collect();
        let lines: Vec<String> = reached
            .iter()
            .filter(|p| !args.list && args.is_ignored(&p.trial))
            .filter_map(|p| p.unmet())
            .map(|u| format!("{}{}", refusal::PREFIX, u.line))
            .collect();
        // The names proposal, A2 row 19: this line "replaces the older filter
        // line when every scenario the filter matched is unmet". A selection
        // that also reached a parked scenario keeps the older line.
        let only_unmet = (!unmet.is_empty() && unmet.len() == reached.len()).then(|| {
            let under = match &args.filter {
                Some(f) => needs::Under::Filter(f),
                None => needs::Under::Skips,
            };
            let text = needs::all_unmet(dir, under, &unmet, scenarios > unmet.len());
            format!("{}{text}", refusal::PREFIX)
        });
        HostReport {
            lines: (!lines.is_empty()).then(|| lines.join("\n")),
            only_unmet,
            reached_a_scenario,
            relabelled,
        }
    }
}

/// Run the trials and apply the filter guard (see
/// `Features::__unsupervised_run_with` in `seam.rs`, which documents it).
fn guarded_report(
    args: &Arguments,
    watch: &Watch,
    trials: Vec<Trial>,
    dir: &str,
    host: HostReport,
) -> report::RunReport {
    let listed = trials.iter().filter(|t| !args.is_filtered_out(t)).count();
    let conclusion = libtest_mimic::run(args, trials);
    let nextest = nextest_exact(args);
    let mut report = report::RunReport {
        conclusion,
        refusal: None,
        note: host.lines,
    };
    let Some(sel) = Selection::of(args) else {
        return report;
    };
    let what = &sel.subject;
    if args.list {
        if listed == 0 {
            report.note = Some(format!("gherkin-cargo-test: {what} lists nothing in {dir}"));
        }
        return report;
    }
    if report.conclusion.num_failed > 0 {
        return report;
    }
    // nextest starts a process for one trial, a check's too, so a process that
    // ran no scenario is its normal case. Not one that reached only an unmet
    // scenario without `--ignored`: nextest starts it only when the check
    // answered yes in the listing's process, and would count exit 0 as a pass
    // (D48, D50). Nor one that was asked for under a label the scenario does
    // not have here: it ran nothing for the same reason. DECIDED IN UNIT G,
    // for review: where the scenario is not unmet here (the check answered no
    // to the listing), the older "ran no scenario" line says it.
    if nextest
        && !host.relabelled
        && (args.ignored || args.include_ignored || host.only_unmet.is_none())
    {
        return report;
    }
    if watch.ran.load(Ordering::Relaxed) == 0 {
        // Not the harness's count of ignored trials: under `--bench` it
        // counts the runner's own checks too. No flag is asked beside this:
        // without `--bench` a reached scenario under `--ignored` or
        // `--include-ignored` has run, or its line is `only_unmet`'s.
        let parked_left_parked = host.reached_a_scenario;
        report.refusal = Some(if let Some(line) = host.only_unmet {
            line
        } else if parked_left_parked {
            format!(
                "gherkin-cargo-test: {what} matched only ignored scenarios in {dir}; no scenario ran"
            )
        } else {
            format!(
                    "gherkin-cargo-test: {what} ran no scenario in {dir}; {}, pick that target: cargo test --test <target> -- {}",
                    if args.filter.is_some() {
                        "if it names a scenario of another test target"
                    } else {
                        "if the scenarios it leaves are in another test target"
                    },
                    sel.command
                )
        });
    }
    report
}

/// A run's selection as the guard's messages name it.
struct Selection {
    /// `the filter "F"`, `the selection --skip "S"`, or
    /// `the filter "F" with --skip "S"`.
    subject: String,
    /// The same selection as harness arguments: `"F" --skip "S"`.
    command: String,
}

impl Selection {
    /// None when neither a name filter nor a `--skip` was given.
    fn of(args: &Arguments) -> Option<Selection> {
        let skips = args
            .skip
            .iter()
            .map(|s| format!("--skip \"{s}\""))
            .collect::<Vec<_>>()
            .join(" ");
        match (&args.filter, skips.is_empty()) {
            (None, true) => None,
            (Some(f), true) => Some(Selection {
                subject: format!("the filter \"{f}\""),
                command: format!("\"{f}\""),
            }),
            (None, false) => Some(Selection {
                subject: format!("the selection {skips}"),
                command: skips,
            }),
            (Some(f), false) => Some(Selection {
                subject: format!("the filter \"{f}\" with {skips}"),
                command: format!("\"{f}\" {skips}"),
            }),
        }
    }
}

/// `RunReport` stands in a module of its own, so that its public name is in
/// the crate only with the feature of the two functions that return it.
mod report {
    use libtest_mimic::Conclusion;

    /// What `Features::__unsupervised_run_with` concluded: libtest-mimic's counts, why the run
    /// must fail although no trial said so, and what fails nothing.
    #[doc(hidden)]
    pub struct RunReport {
        pub conclusion: Conclusion,
        /// Set in two cases where the run must fail although no trial said why. A
        /// refusal that a step raised and caught (a pattern refused by a
        /// `StepRegistry` of the step's own) is not one of them: nothing in the
        /// report tells of it, and only `run` ends red for it.
        ///
        /// 1. A refusal of a feature file or of a folder (a character a reader
        ///    cannot see, a file that is not UTF-8, names that collide, a need
        ///    that is undeclared, unused, undecided, lacking on a host said to
        ///    have everything, or declared twice with two answers, a tag that is
        ///    nearly a need tag), or a fault of one (a file that cannot be read
        ///    or does not parse; a folder that is missing, empty, unreadable or
        ///    no folder), is on the process-wide record and its failing check
        ///    trial did not run in
        ///    this call (a selection left it out: a name filter, `--skip`,
        ///    `--exact`, `--ignored`, `--list`; or `--bench`, which runs none).
        ///    The text is the refusal's, with the runner's prefix, one line per
        ///    refusal: the folder's first, then the files' in their order. Set also
        ///    when another trial failed. If the filter guard's verdict applies
        ///    too, this is the one shown.
        /// 2. Otherwise, a selection (a name filter, a `--skip`, or both) under
        ///    which no scenario ran: the filter guard. The text names the filter
        ///    and the skip patterns that were given, and the feature directory.
        ///    Never set then when a trial failed, under `--list`, or under
        ///    cargo-nextest with `--exact` (but see `__unsupervised_run_with`). When every scenario the selection
        ///    reached is one this host cannot run, it is the `all-unmet` text.
        pub refusal: Option<String>,
        /// Something to say that fails nothing: under `--list`, a selection that
        /// lists nothing; otherwise the scenarios this host could not run, one
        /// line each, with the needs it lacks (those the selection reached and
        /// whose body did not run).
        pub note: Option<String>,
    }
}

/// The refusal for a second name filter, or None. The harness takes ONE
/// filter (libtest-mimic's `Arguments.filter`); libtest itself would OR
/// several. Naming both here, before the argument parser runs, replaces its
/// generic `unexpected argument` with the fix: one filter per run.
///
/// A positional is any argument that is not a flag and not a flag's value,
/// read the way libtest-mimic 0.8's parser (clap) reads it: a lone `-` is a
/// positional, and after the first bare `--` EVERY argument is one, so
/// `-- --list zzz` is two filters. The flags below are the ones libtest-mimic
/// 0.8 gives a separate value; `--flag=value` is one argument and needs no
/// entry.
fn second_filter_refusal(argv: &[String]) -> Option<String> {
    const TAKES_VALUE: [&str; 6] = [
        "--skip",
        "--test-threads",
        "--logfile",
        "--color",
        "--format",
        "-Z",
    ];
    let mut filters: Vec<&str> = Vec::new();
    let mut args = argv.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            filters.extend(args.by_ref().map(String::as_str));
        } else if TAKES_VALUE.contains(&arg.as_str()) {
            args.next();
        } else if arg == "-" || !arg.starts_with('-') {
            filters.push(arg);
        }
    }
    if filters.len() < 2 {
        return None;
    }
    let named = filters
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(" and ");
    Some(format!(
        "gherkin-cargo-test: {} name filters were given ({named}); a run takes one filter — run them one at a time",
        filters.len()
    ))
}

#[cfg(test)]
mod characters_unit {
    use super::*;

    /// A feature file that holds a refused character fails its own check
    /// trial and is on record, so the run places no manifest (D21, D152).
    #[test]
    fn a_refused_file_is_on_record_and_fails_its_own_check_trial() {
        let dir = std::env::temp_dir().join(format!("gct-characters-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("c.feature");
        fs::write(&file, "Feature: C\u{200B}\n").unwrap();
        let before = refusal::recorded();
        let Ok(host) = needs::Host::judge("c".into(), Vec::new(), false, &[]) else {
            panic!("no need is declared, so nothing is asked");
        };
        let trials = feature_trials::<()>(
            &Source {
                path: &file,
                shown: place_path(&file),
                read: file.clone(),
            },
            StepRegistry::new(),
            "c",
            Wip::No,
            None,
            Watch::new(None),
            &host,
        );
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(trials.len(), 1);
        assert_eq!(trials[0].trial.name(), "c :: parses");
        assert_eq!(refusal::recorded(), before + 1);
        let said = refusal::unshown_lines().expect("a file refusal not yet shown");
        assert!(
            said.contains(": error[invisible-character]: column 11 holds U+200B "),
            "{said}"
        );
    }
}

#[cfg(test)]
mod manifest_unit {
    use super::{json_string, relative_to};
    use std::path::Path;

    // The byte-level parity pins with the node sibling's manifest writer;
    // everything behavioral lives in tests/manifest-proof.rs.

    #[test]
    fn json_string_matches_json_stringify() {
        assert_eq!(json_string("plain"), "\"plain\"");
        assert_eq!(json_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(json_string("\u{08}\t\n\u{0c}\r"), "\"\\b\\t\\n\\f\\r\"");
        assert_eq!(json_string("\u{01}\u{1f}"), "\"\\u0001\\u001f\"");
        // DEL, non-ASCII, and U+2028 stay raw — exactly as JSON.stringify
        // leaves them.
        assert_eq!(json_string("\u{7f}é😀\u{2028}"), "\"\u{7f}é😀\u{2028}\"");
    }

    #[test]
    fn row_sort_is_code_point_order() {
        // U+FF3A (Ｚ) < U+1F600 (😀) by code point; a UTF-16 code-unit sort
        // (JS's native string order) would flip these. The node sibling
        // implements code-point comparison explicitly to match this natural
        // Rust order — see its compareCodePoints.
        let mut rows = vec!["😀 emoji", "Ｚ fullwidth"];
        rows.sort();
        assert_eq!(rows, vec!["Ｚ fullwidth", "😀 emoji"]);
    }

    #[test]
    fn file_paths_relativize_against_the_manifest_dir() {
        // The node sibling's path.relative over resolved paths: a feature
        // inside the manifest's directory yields a bare subpath, one outside
        // gets an honest `..` per remaining base component. (Path equality is
        // component-wise, so these pins hold on every separator.)
        assert_eq!(
            relative_to(
                Path::new("/repo/features"),
                Path::new("/repo/features/counter.feature")
            ),
            Path::new("counter.feature")
        );
        assert_eq!(
            relative_to(
                Path::new("/repo/out/deep"),
                Path::new("/repo/features/counter.feature")
            ),
            Path::new("../../features/counter.feature")
        );
    }
}

#[cfg(test)]
mod second_filter_unit {
    use super::second_filter_refusal;

    fn refuse(args: &[&str]) -> Option<String> {
        let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        second_filter_refusal(&argv)
    }

    #[test]
    fn no_args_and_one_filter_are_fine() {
        assert_eq!(refuse(&[]), None);
        assert_eq!(refuse(&["Counter"]), None);
    }

    #[test]
    fn two_filters_are_named_in_order_in_quotes() {
        let m = refuse(&["alpha", "beta"]).expect("refused");
        assert!(m.contains("2 name filters"), "{m}");
        assert!(m.contains("(\"alpha\" and \"beta\")"), "{m}");
    }

    #[test]
    fn three_filters_are_all_named() {
        let m = refuse(&["a", "b", "c"]).expect("refused");
        assert!(m.contains("3 name filters"), "{m}");
        assert!(m.contains("\"a\" and \"b\" and \"c\""), "{m}");
    }

    #[test]
    fn values_of_separate_value_flags_are_not_filters() {
        for flags in [
            ["--skip", "x"],
            ["--test-threads", "4"],
            ["--color", "always"],
            ["--format", "pretty"],
            ["--logfile", "f"],
            ["-Z", "unstable-options"],
        ] {
            assert_eq!(refuse(&[flags[0], flags[1], "Counter"]), None, "{flags:?}");
            assert_eq!(refuse(&["Counter", flags[0], flags[1]]), None, "{flags:?}");
            // ...but a real second filter beside them still counts.
            let m = refuse(&["one", flags[0], flags[1], "two"]).expect("refused");
            assert!(m.contains("\"one\" and \"two\""), "{flags:?}: {m}");
        }
    }

    #[test]
    fn equals_forms_are_one_argument() {
        assert_eq!(
            refuse(&["--skip=x", "--test-threads=4", "--color=never", "Counter"]),
            None
        );
        // `--skip=x` takes no separate value, so both words after it are
        // filters.
        let m = refuse(&["--skip=x", "one", "two"]).expect("refused");
        assert!(m.contains("(\"one\" and \"two\")"), "{m}");
    }

    #[test]
    fn filters_are_named_in_the_order_given() {
        let m = refuse(&["beta", "alpha"]).expect("refused");
        assert!(m.contains("(\"beta\" and \"alpha\")"), "{m}");
    }

    #[test]
    fn after_a_bare_double_dash_every_argument_is_a_filter() {
        // clap's reading: `-- --list zzz` is two positionals.
        let m = refuse(&["--", "--list", "zzz"]).expect("refused");
        assert!(m.contains("2 name filters"), "{m}");
        assert!(m.contains("(\"--list\" and \"zzz\")"), "{m}");
        let m = refuse(&["Counter", "--", "--skip", "x"]).expect("refused");
        assert!(m.contains("\"Counter\" and \"--skip\" and \"x\""), "{m}");
        // One positional after `--` is one filter, and `--` itself is none.
        assert_eq!(refuse(&["--exact", "--", "--list"]), None);
        assert_eq!(refuse(&["Counter", "--"]), None);
    }

    #[test]
    fn a_lone_dash_is_a_filter() {
        let m = refuse(&["-", "x"]).expect("refused");
        assert!(m.contains("(\"-\" and \"x\")"), "{m}");
    }

    #[test]
    fn boolean_flags_are_not_filters() {
        assert_eq!(
            refuse(&[
                "--exact",
                "--nocapture",
                "--include-ignored",
                "--ignored",
                "--list",
                "-q",
                "Counter"
            ]),
            None
        );
    }

    #[test]
    fn a_filter_with_spaces_is_one_filter() {
        assert_eq!(refuse(&["Counter :: increment once"]), None);
        let m = refuse(&["Counter :: a b", "other one"]).expect("refused");
        assert!(m.contains("\"Counter :: a b\" and \"other one\""), "{m}");
    }
}

#[cfg(test)]
mod name_check_unit {
    use super::{name_collision, off_the_drive, place_path, readable_features, Features};
    use std::path::{Component, Path, PathBuf, Prefix};

    #[test]
    fn a_place_path_is_the_same_whatever_way_the_folder_was_given() {
        for given in [
            "features/counter.feature",
            "./features/counter.feature",
            "features/../features/counter.feature",
        ] {
            assert_eq!(place_path(Path::new(given)), "features/counter.feature");
        }
        let abs = std::env::current_dir()
            .unwrap()
            .join("features/counter.feature");
        assert_eq!(place_path(&abs), "features/counter.feature");
    }

    /// Only Windows has paths relative to a drive, so only there can this test
    /// show that one is made absolute (CI runs it), and only in a build folder
    /// that begins with a drive's letter. On every system it shows that no
    /// other path changes.
    #[test]
    fn a_path_relative_to_a_drive_is_made_absolute_and_no_other_path_changes() {
        for given in [
            "features",
            "./features",
            "../features/.",
            "/features",
            r"\features",
            r"C:\features",
            r"C:\features\..\other",
            r"\\server\share\features",
            r"\\?\C:\features",
            "",
        ] {
            let resolved = off_the_drive(PathBuf::from(given));
            assert_eq!(resolved.as_os_str(), given);
        }
        let cwd = std::env::current_dir().unwrap();
        match cwd.components().next() {
            Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)) => {
                let mut given = p.as_os_str().to_os_string();
                given.push("features");
                assert_eq!(off_the_drive(given.into()), cwd.join("features"));
            }
            // A network share, or the verbatim form (`\\?\C:\...`): no path is
            // relative to it.
            Some(Component::Prefix(_)) => {}
            // A name with a colon is an ordinary one here.
            _ => {
                let resolved = off_the_drive(PathBuf::from("C:features"));
                assert_eq!(resolved.as_os_str(), "C:features");
            }
        }
    }

    /// A path given through a link to the working folder, or to a folder above
    /// it, has the place it has without the link; a link inside the project
    /// keeps its own name, and a path elsewhere stays as it was.
    #[cfg(unix)]
    #[test]
    fn a_path_given_through_a_link_has_the_place_it_has_without_it() {
        use std::os::unix::fs::symlink;
        let top = std::env::temp_dir().join(format!("gct-by-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        for folder in ["real/project/features", "real/shared", "elsewhere"] {
            std::fs::create_dir_all(top.join(folder)).unwrap();
        }
        let top = std::fs::canonicalize(&top).unwrap();
        symlink(top.join("real"), top.join("link")).unwrap();
        symlink("../shared", top.join("real/project/cases")).unwrap();
        symlink(".", top.join("real/project/again")).unwrap();
        let cwd = top.join("real/project");
        for (given, place) in [
            ("link/project/features/a.feature", "features/a.feature"),
            ("link/project/cases/a.feature", "cases/a.feature"),
            ("link/project/again/a.feature", "again/a.feature"),
            ("link/project/not/there/yet.ndjson", "not/there/yet.ndjson"),
            ("link/shared/a.feature", "../shared/a.feature"),
            ("real/project/cases/a.feature", "cases/a.feature"),
            ("elsewhere/a.feature", "../../elsewhere/a.feature"),
        ] {
            let file = super::absolute_beside(&cwd, &top.join(given));
            assert_eq!(super::relative_to(&cwd, &file), Path::new(place), "{given}");
        }
        // Through the working folder of this process, as the refusals do.
        let here = top.join("here");
        symlink(std::env::current_dir().unwrap(), &here).unwrap();
        assert_eq!(
            place_path(&here.join("features/a.feature")),
            "features/a.feature"
        );
        std::fs::remove_dir_all(&top).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_a_backslash_is_part_of_a_file_name() {
        assert_eq!(
            place_path(Path::new("cases/a\\b.feature")),
            "cases/a\\b.feature"
        );
    }

    fn folder(tag: &str, files: &[(&str, &str)]) -> Vec<PathBuf> {
        let dir = std::env::temp_dir().join(format!("gct-name-check-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        files
            .iter()
            .map(|(name, text)| {
                let p = dir.join(name);
                std::fs::write(&p, text).unwrap();
                p
            })
            .collect()
    }

    /// The comparison's digest of the files is over the files in the order of
    /// their names, whatever order the file system lists them in (ext4 by a
    /// hash, tmpfs the newest first; NTFS and APFS by name, where this cannot
    /// fail). Else a folder of each process's own could be refused.
    #[test]
    fn the_files_are_compared_in_the_order_of_their_names() {
        let names = ["a", "b", "c", "d", "e", "f", "g", "h"].map(|n| format!("{n}.feature"));
        let given: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x")).collect();
        let dir = folder("order", &given)[0].parent().unwrap().to_path_buf();
        let mut text = Vec::new();
        for name in &names {
            for word in [name.as_str(), "read", "x"] {
                text.extend_from_slice(&(word.len() as u64).to_le_bytes());
                text.extend_from_slice(word.as_bytes());
            }
        }
        let files = Features::new(&dir).about_to_run()[0].clone();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(files, crate::sha256::hex(&text));
    }

    /// Two lists of words that join to the same bytes are not one: each word
    /// is compared with its length.
    #[test]
    fn two_lists_of_names_that_join_to_the_same_text_differ() {
        let names = |name: &str, explanation: &str| {
            let features = Features::new("features").need(name, explanation, || true);
            features.about_to_run()[2].clone()
        };
        assert_ne!(names("join-ab", "c d"), names("join-a", "bc d"));
    }

    /// Each word of a given name is compared, the name of the call among them.
    #[test]
    fn a_name_given_otherwise_differs() {
        fn step(_: &mut crate::StepRegistry<()>) {}
        let of = |f: Features| f.about_to_run()[2].clone();
        let new = || Features::new("features");
        let need = |name: &str| of(new().need(name, "One reason.", || true));
        assert_ne!(need("sandbox"), need("gpu"));
        let parked = |base: &str| of(new().wip_scenarios(base, ["s"]));
        assert_ne!(parked("a"), parked("b"));
        let given = |bound: &str, wip: &str| of(new().feature(bound, step).wip(wip));
        assert_ne!(given("a", "b"), given("b", "a"));
    }

    /// No folder and an empty one differ, though both list no file: the check
    /// that says which is one that a selection can leave out.
    #[test]
    fn no_folder_and_an_empty_one_differ() {
        let dir = std::env::temp_dir().join(format!("gct-no-folder-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let of = |dir: PathBuf| Features::new(dir).about_to_run()[0].clone();
        let (empty, none) = (of(dir.clone()), of(dir.join("none")));
        std::fs::remove_dir(&dir).unwrap();
        assert_ne!(empty, none);
    }

    /// A file this release refuses (an invisible character, a byte-order mark
    /// after the first character, bytes that are not UTF-8) has no names: it
    /// is left out of the check, adds no second record and does not panic;
    /// its own `:: parses` trial reports it.
    #[test]
    fn a_refused_file_is_left_out_of_the_name_check_without_a_record() {
        let good = "Feature: N\n  Scenario: s\n    Given a step\n";
        let files = folder(
            "refused",
            &[
                ("a.feature", good),
                (
                    "b.feature",
                    "Feature: N\n  Scenario: s\u{200B}\n    Given a step\n",
                ),
                (
                    "c.feature",
                    "Feature: N\u{FEFF}\n  Scenario: s\n    Given a step\n",
                ),
            ],
        );
        let bytes = files[0].with_file_name("d.feature");
        std::fs::write(&bytes, b"Feature: N\n  Scenario: s\n    Given a step\xFF\n").unwrap();
        let mut all = files;
        all.push(bytes);
        assert!(name_collision(&readable_features(&all)).is_none());
        // The record is process-wide and other tests of this binary push onto
        // it at any time: look only for a text about THIS test's own folder.
        let mine = format!("gct-name-check-{}-refused", std::process::id());
        let said = super::refusal::unshown_lines().unwrap_or_default();
        assert!(!said.contains(&mine), "{said}");
    }

    #[test]
    fn the_feature_line_is_the_line_of_the_feature_keyword() {
        // Tags and a comment above `Feature:` (the Feature line is not line 1).
        let files = folder(
            "line",
            &[
                (
                    "a.feature",
                    "@x\n# c\nFeature: N\n  Scenario: s\n    Given a step\n",
                ),
                (
                    "b.feature",
                    "\n\n\nFeature: N\n  Scenario: t\n    Given a step\n",
                ),
            ],
        );
        let c = name_collision(&readable_features(&files)).expect("a collision");
        assert!(c.message.contains("b.feature:4"), "{}", c.message);
        match &c.place {
            crate::refusal::Place::Line { file, line } => {
                assert_eq!(*line, 3);
                // Relative to the working directory, not as given.
                #[cfg(unix)]
                assert!(!Path::new(file).is_absolute(), "{file}");
                #[cfg(not(unix))]
                let _ = file;
            }
            other => panic!("{other:?}"),
        }
    }

    // Second read, claim 6.1: two files whose names are not UTF-8 print as the
    // same text, and must still be two files to the test-name pass.
    #[cfg(unix)]
    #[test]
    fn two_files_with_one_lossy_name_are_still_two_files() {
        use std::os::unix::ffi::OsStrExt;
        let dir = std::env::temp_dir().join(format!("gct-name-check-{}-lossy", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join(std::ffi::OsStr::from_bytes(b"\x80.feature"));
        let b = dir.join(std::ffi::OsStr::from_bytes(b"\x81.feature"));
        let one = "Feature: Counter\n  Scenario: totals :: a total is shown\n    Given a step\n";
        let two = "Feature: Counter :: totals\n  Scenario: a total is shown\n    Given a step\n";
        if let Err(e) = std::fs::write(&a, one) {
            // EILSEQ, on macOS and on Linux: a file system that takes no such
            // name, so there the case cannot arise. Any other error is a fault.
            assert!(matches!(e.raw_os_error(), Some(92 | 84)), "{e}");
            let _ = std::fs::remove_dir_all(&dir);
            // Past the test harness, which hides what a passing test prints.
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "two_files_with_one_lossy_name_are_still_two_files: NOT PROVED here: this file \
                 system refuses a name that is not valid UTF-8 ({e})"
            );
            return;
        }
        std::fs::write(&b, two).unwrap();
        let c = name_collision(&readable_features(&[a, b]))
            .expect("the test name is shared by two files");
        assert_eq!(c.name.as_str(), "duplicate-test-name");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Second read, claim 2.3: a place that stays absolute (no working
    // directory to be relative to) keeps a Unix backslash.
    #[cfg(unix)]
    #[test]
    fn an_absolute_place_keeps_a_unix_backslash() {
        assert_eq!(
            super::place_text_of(Path::new("/d/a\\b.feature")),
            "/d/a\\b.feature"
        );
    }

    #[test]
    fn outline_rows_are_compared_by_the_names_the_parser_expands() {
        // `A :: b :: c 1 [1]` is the expanded name of the outline's row and the
        // name of the other file's scenario.
        let outline = "Feature: A\n  Scenario Outline: b :: c <n>\n    Given a step\n    Examples:\n      | n |\n      | 1 |\n";
        let plain = "Feature: A :: b\n  Scenario: c 1 [1]\n    Given a step\n";
        let files = folder("o1", &[("a.feature", outline), ("b.feature", plain)]);
        let c = name_collision(&readable_features(&files)).expect("the expanded name collides");
        assert_eq!(c.name.as_str(), "duplicate-test-name");
        // The place is the outline's line (the scenario line), not the
        // feature line (second read, claim 8.2).
        match &c.place {
            crate::refusal::Place::Line { line, .. } => assert_eq!(*line, 2),
            other => panic!("{other:?}"),
        }
        assert!(c.message.contains("b.feature:2"), "{}", c.message);
        // A row that expands to another name does not.
        let other = "Feature: A :: b\n  Scenario: c 1 [2]\n    Given a step\n";
        let files = folder("o2", &[("a.feature", outline), ("b.feature", other)]);
        assert!(name_collision(&readable_features(&files)).is_none());
    }
}
