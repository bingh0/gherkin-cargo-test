// A project whose scenarios need something of the host, and its runs: this
// binary again, started in the project's folder as the project's test target.
// Shared by tests/host-needs.rs and tests/features-0.13.rs, each of which calls
// `child_mode` first in its `main`.

// Each of the two uses a part of it.
#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::exit;
use std::sync::atomic::{AtomicUsize, Ordering};

use gherkin_cargo_test::{Features, StepRegistry};

use super::evidence::Command;
use super::needs::{declare, declare_again, Check};
use super::project::{Project, Ran, CHILD_VAR, MANIFEST, OLDER};

const NEEDS_VAR: &str = "GCT_HOST_NEEDS_CHILD";
/// The project's file of declarations, as this test target was compiled from
/// it: the project holds a copy at the same path, so a place can be found.
const NEEDS_FILE: &str = "tests/needs/needs.rs";
pub const LINE_8: &str = "tests/needs/needs.rs:8";
pub const LINE_14: &str = "tests/needs/needs.rs:14";
pub const SANDBOX: &str = "These scenarios start a sandbox, and this host cannot make one.";

fn log(name: &str, line: &str) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(name)
        .expect("open a log");
    file.write_all(format!("{line}\n").as_bytes())
        .expect("write a log");
}

static ASKS: AtomicUsize = AtomicUsize::new(0);

/// The check of a need: logs that it was asked, then answers.
fn check(name: &str, answer: &str) -> Check {
    let (name, answer) = (name.to_string(), answer.to_string());
    Box::new(move || {
        log("asked.log", &name);
        match answer.split_once(' ').unwrap_or((&answer, "")) {
            ("yes", _) => true,
            ("no", _) => false,
            // A check that does what the README says it must not do.
            ("moves", to) => {
                std::env::set_current_dir(to).expect("change the folder");
                false
            }
            ("panic", text) => panic!("{}", text.replace("\\r", "\r").replace("\\n", "\n")),
            // An answer that changes between two asks of one process.
            ("turn", _) => ASKS.fetch_add(1, Ordering::Relaxed) == 0,
            ("exit", code) => exit(code.parse().expect("a code")),
            _ => panic!("no answer {answer}"),
        }
    })
}

/// The project's test target: what `project.txt` says, one line for each
/// builder call.
pub fn child_mode() {
    if std::env::var_os(NEEDS_VAR).is_none() {
        return;
    }
    let spec = fs::read_to_string("project.txt").expect("the project says what it is");
    let lines: Vec<Vec<&str>> = spec.lines().map(|l| l.split('\t').collect()).collect();
    let has = |word: &str| lines.iter().any(|l| l[0] == word);
    let build = || {
        let dir = lines
            .iter()
            .find(|l| l[0] == "dir")
            .map_or("features", |l| l[1]);
        let mut f = Features::new(dir);
        let mut bound: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for l in &lines {
            match l[..] {
                ["need", name, why, answer] => {
                    let name = name.replace("\\n", "\n");
                    f = declare(f, &name, why, check(&name, answer))
                }
                ["again", name, why, answer] => {
                    f = declare_again(f, name, why, check(name, answer))
                }
                ["every"] => f = f.every_need_met(),
                ["manifest"] => f = f.manifest(MANIFEST),
                ["manifest-at", path] => f = f.manifest(path),
                ["wip", base] => f = f.wip(base),
                ["bind", base, pattern, outcome] => {
                    let def = (pattern.to_string(), outcome.to_string());
                    match bound.iter_mut().find(|(b, _)| b == base) {
                        Some((_, defs)) => defs.push(def),
                        None => bound.push((base.to_string(), vec![def])),
                    }
                }
                _ => {}
            }
        }
        for (base, defs) in bound {
            f = f.feature(&base, move |reg: &mut StepRegistry<()>| {
                for (pattern, outcome) in defs {
                    let shown = pattern.clone();
                    reg.define(&pattern, move |_, _, _| {
                        log("ran.log", &shown);
                        assert!(outcome != "fail", "the step fails");
                    });
                }
            });
        }
        f
    };
    // A project that swallows what its declarations raise.
    if has("caught") {
        let caught = catch_unwind(AssertUnwindSafe(build));
        assert!(caught.is_err());
        Features::new("other").run();
    }
    // Two directories of one process, each with the declarations.
    if has("twice") {
        drop(build());
    }
    if has("other-place") {
        let f = Features::new("other");
        drop(declare_again(f, "sandbox", SANDBOX, check("sandbox", "no")));
    }
    if has("other-words") {
        let f = Features::new("other");
        drop(declare(
            f,
            "sandbox",
            "Another sentence.",
            check("sandbox", "no"),
        ));
    }
    // One process that runs its directory a second time.
    if has("two") {
        for _ in 0..2 {
            let report = build().__unsupervised_run_with(&libtest_mimic::Arguments::from_args());
            println!("failed: {}", report.conclusion.has_failed());
        }
        exit(0)
    }
    let features = build();
    if has("seam") {
        let report = features.__unsupervised_run_with(&libtest_mimic::Arguments::from_args());
        println!("refusal: {:?}", report.refusal);
        println!("note: {:?}", report.note);
        exit(0)
    }
    if has("trials") {
        for t in features.__unsupervised_build_trials() {
            println!("trial [{}] {} {}", t.kind(), t.name(), t.has_ignored_flag());
        }
        exit(0)
    }
    features.run()
}

// --- The project ----------------------------------------------------------------

/// A scenario: its title, its tags, its one step.
pub type Sc<'a> = (&'a str, &'a str, &'a str);

pub struct Suite {
    pub project: Project,
    spec: String,
}

pub fn feature_text(name: &str, tags: &str, scenarios: &[Sc]) -> String {
    let mut text = String::new();
    if !tags.is_empty() {
        text.push_str(&format!("{tags}\n"));
    }
    text.push_str(&format!("Feature: {name}\n"));
    for (title, tags, step) in scenarios {
        text.push('\n');
        if !tags.is_empty() {
            text.push_str(&format!("  {tags}\n"));
        }
        text.push_str(&format!("  Scenario: {title}\n    Then {step}\n"));
    }
    text
}

impl Suite {
    pub fn new() -> Suite {
        let project = Project::new(&[]);
        fs::remove_file(project.dir.join("features/counter.feature")).expect("start empty");
        fs::create_dir_all(project.dir.join("tests/needs")).expect("make the tests folder");
        project.write(NEEDS_FILE, include_str!("needs.rs"));
        Suite {
            project,
            spec: String::new(),
        }
    }

    /// Have the child use an unsupervised function (`seam`, `trials` or
    /// `two`), and ask for no manifest: only `run()` places one.
    pub fn unsupervised(mut self, mode: &str) -> Suite {
        self.spec = self.spec.replace("manifest\n", "");
        self.say(&[mode])
    }

    pub fn say(mut self, line: &[&str]) -> Suite {
        self.add(line);
        self
    }

    pub fn add(&mut self, line: &[&str]) {
        self.spec.push_str(&line.join("\t"));
        self.spec.push('\n');
    }

    pub fn need(self, name: &str, why: &str, answer: &str) -> Suite {
        self.say(&["need", name, why, answer])
    }

    /// A feature file, and one passing definition for each of its sentences.
    pub fn feature(mut self, base: &str, name: &str, tags: &str, scenarios: &[Sc]) -> Suite {
        self.file(base, &feature_text(name, tags, scenarios));
        self.bind_all(base, scenarios);
        self
    }

    pub fn bind_all(&mut self, base: &str, scenarios: &[Sc]) {
        let mut steps: Vec<&str> = scenarios.iter().map(|s| s.2).collect();
        steps.sort();
        steps.dedup();
        for step in steps {
            self.add(&["bind", base, &format!("^{step}$"), "pass"]);
        }
    }

    pub fn file(&mut self, base: &str, text: &str) {
        self.project
            .write(&format!("features/{base}.feature"), text);
    }

    /// Ask for a manifest, with an earlier run's in its place.
    pub fn manifest(self) -> Suite {
        self.project.write(MANIFEST, OLDER);
        self.say(&["manifest"])
    }

    pub fn command(&self, args: &[&str]) -> Command {
        self.project.write("project.txt", &self.spec);
        for log in ["asked.log", "ran.log"] {
            self.project.write(log, "");
        }
        let mut cmd = self.project.command("", args);
        cmd.env_remove(CHILD_VAR).env(NEEDS_VAR, "1");
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Ran {
        Ran::of(self.command(args).output().expect("start a run"))
    }

    /// The needs whose check the last run asked, in order.
    pub fn asked(&self) -> Vec<String> {
        self.log("asked.log")
    }

    /// The definitions whose code the last run ran.
    pub fn ran(&self) -> Vec<String> {
        let mut ran = self.log("ran.log");
        ran.sort();
        ran
    }

    fn log(&self, name: &str) -> Vec<String> {
        self.project
            .read(name)
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub fn manifest_text(&self) -> String {
        self.project.read(MANIFEST)
    }
}

/// One trial of a run's output: its name, and its label and outcome.
pub fn outcome(ran: &Ran, name: &str) -> Vec<String> {
    ran.stdout
        .lines()
        .filter_map(|l| l.strip_prefix("test "))
        .filter_map(|l| l.rsplit_once(" ... "))
        .filter_map(|(t, outcome)| {
            let (kind, title) = match t.trim_start().strip_prefix('[') {
                Some(rest) => rest.split_once(']')?,
                None => ("", t),
            };
            (title.trim() == name).then(|| format!("{kind} {outcome}").trim().to_string())
        })
        .collect()
}

/// How often `text` stands in what the run printed, both streams together.
pub fn times(ran: &Ran, text: &str) -> usize {
    ran.stdout.matches(text).count() + ran.stderr.matches(text).count()
}
