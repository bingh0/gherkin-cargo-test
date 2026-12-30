// Steps for host-needs.feature, host-skips-in-the-verdict.feature and the row
// about an all-unmet run of rulings-of-2026-12-03.feature (D35 to D51, D56,
// D76, D77, D112, D119, D133, D139 to D146, D165), the Rust runner's rows.
// Included by tests/features-0.13.rs as a module. Every run is a real child
// process: this binary again, as the test target of a project in a folder of
// its own (tests/needs/suite.rs). The other cases, every selection and the
// exact words of every line are proved by tests/host-needs.rs.
//
// "needs.js", line 8 is, for this runner, the `.need(...)` call on line 8 of
// the project's tests/needs/needs.rs (map: Rust counterparts).

use std::fs;
use std::path::Path;

use gherkin_cargo_test::{execute_steps, parse_feature, StepRegistry};

use crate::evidence::Command;
use crate::project::{Ran, MANIFEST, OLDER, PREFIX};
use crate::suite::{outcome, times, Suite, LINE_14, LINE_8, SANDBOX};

const FEATURE: &str = "Sandboxed runs";
const CONFINED: &str = "a sandboxed run is confined";
const SAVED: &str = "the counter is saved";
/// The one sentence the features name; every other scenario has one of its own.
const REFUSES: &str = "the sandbox refuses the write";
const SIBLING: &str = include_str!("../fixtures/host-needs/sibling.txt");

/// The JavaScript runner's own line for a case (its output, vendored), with
/// what differs between the runners by rule put in this runner's form: the
/// prefix, the declaration's file, and how a raised error is printed (the
/// names proposal, A1).
fn sibling(case: &str) -> String {
    let line = SIBLING
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(c, _)| *c == case)
        .unwrap_or_else(|| panic!("the sibling's output has the case {case:?}"))
        .1;
    line.replace("gherkin-node-test: ", PREFIX)
        .replace("needs.js:8", LINE_8)
        .replace("raised an error: Error: ", "raised an error: ")
}

#[derive(Default)]
struct Scenario {
    title: String,
    tag_line: String,
    fails: bool,
    unbound: bool,
}

#[derive(Default)]
pub struct W {
    /// Builder calls of the project's test target, need by need: the word, the
    /// name, the explanation, the answer.
    needs: Vec<[String; 4]>,
    every_need_met: bool,
    feature_tags: &'static str,
    scenarios: Vec<Scenario>,
    /// The whole text of the feature file, for the outline.
    outline: bool,
    /// A line separator in a step of a second feature file.
    line_separator: bool,
    maybe: bool,
    earlier_manifest: bool,
    suite: Option<Suite>,
    ran: Option<Ran>,
    /// The manifests of two hosts: the one that has the need, the one that
    /// lacks it.
    manifests: Vec<String>,
}

impl W {
    fn need(&mut self, name: &str, why: &str, answer: &str) {
        let need = ["need", name, why, answer].map(str::to_string);
        self.needs.push(need);
    }

    fn scenario(&mut self, title: &str) -> &mut Scenario {
        let at = match self.scenarios.iter().position(|s| s.title == title) {
            Some(at) => at,
            None => {
                self.scenarios.push(Scenario {
                    title: title.to_string(),
                    ..Scenario::default()
                });
                self.scenarios.len() - 1
            }
        };
        &mut self.scenarios[at]
    }

    fn tag(&mut self, title: &str, tag: &str) {
        let line = &mut self.scenario(title).tag_line;
        *line = format!("{line} {tag}").trim().to_string();
    }

    /// The project as the Givens made it. The first scenario's tag line is on
    /// line 3 of `sandbox.feature`.
    fn project(&self) -> Suite {
        let mut s = Suite::new();
        if self.earlier_manifest {
            s = s.manifest();
        } else {
            s.add(&["manifest"]);
        }
        for need in &self.needs {
            s.add(&need.each_ref().map(String::as_str));
        }
        if self.every_need_met {
            s.add(&["every"]);
        }
        if self.outline {
            s.file(
                "sandbox",
                "Feature: Sandboxed runs\n\n  @needs:sandbox\n  Scenario Outline: run <n>\n    Then it runs\n\n    Examples:\n      | n |\n      | 1 |\n      | 2 |\n      | 3 |\n",
            );
            s.add(&["bind", "sandbox", "^it runs$", "pass"]);
            return s;
        }
        let sentences: Vec<String> = self.scenarios.iter().map(sentence).collect();
        let written: Vec<(&str, &str, &str)> = self
            .scenarios
            .iter()
            .zip(&sentences)
            .map(|(sc, step)| (sc.title.as_str(), sc.tag_line.as_str(), step.as_str()))
            .collect();
        s.file(
            "sandbox",
            &crate::suite::feature_text(FEATURE, self.feature_tags, &written),
        );
        for (sc, step) in self.scenarios.iter().zip(&sentences) {
            if !sc.unbound {
                let outcome = if sc.fails { "fail" } else { "pass" };
                s.add(&["bind", "sandbox", &format!("^{step}$"), outcome]);
            }
        }
        if self.line_separator {
            s.file(
                "ledger",
                "Feature: Ledger\n  Scenario: closed\n    Then the ledger\u{2028}is closed\n",
            );
        }
        s
    }

    fn run(&mut self, args: &[&str]) {
        let suite = self.project();
        self.ran = Some(if self.maybe {
            a_check_that_answers_maybe(&suite)
        } else {
            suite.run(args)
        });
        self.suite = Some(suite);
    }

    /// A run whose manifest the Then reads. D165: a run in which every scenario
    /// is unmet places none, so a project of unmet and parked scenarios alone
    /// gets one runnable scenario beside, in a file of its own, as the sibling
    /// binds these sentences; the sentences stay as they are.
    fn full_run(&mut self) {
        let mut suite = self.project();
        if !self.scenarios.iter().any(|s| s.tag_line.is_empty()) {
            let beside = [("a companion runs", "", "the companion ran")];
            suite = suite.feature("companion", "Companion", "", &beside);
        }
        self.ran = Some(suite.run(&[]));
        self.suite = Some(suite);
    }

    fn ran(&self) -> &Ran {
        self.ran.as_ref().expect("the suite has run")
    }

    fn output(&self) -> String {
        let r = self.ran();
        format!("code {:?}\n{}\n{}", r.code, r.stdout, r.stderr)
    }

    /// The line about a scenario this host did not run; there is one at most.
    fn unmet_line(&self, title: &str) -> Option<&str> {
        let mark = format!(": unmet: \"{FEATURE} :: {title}\" was not run on this host. ");
        let said = self.ran().said();
        let mut lines = said.into_iter().filter(|l| l.contains(&mark));
        let line = lines.next();
        assert!(lines.next().is_none(), "said twice:\n{}", self.output());
        line
    }

    /// Reported as not run on this host: the line, the label of the trial, and
    /// no step code ran for it.
    fn reported_unmet(&self, title: &str) -> &str {
        let line = self
            .unmet_line(title)
            .unwrap_or_else(|| panic!("no line for {title:?}:\n{}", self.output()));
        let trial = outcome(self.ran(), &format!("{FEATURE} :: {title}"));
        assert_eq!(trial, ["unmet ignored"], "{}", self.output());
        self.did_not_run(title);
        line
    }

    fn did_not_run(&self, title: &str) {
        let suite = self.suite.as_ref().expect("a suite");
        let own = Scenario {
            title: title.to_string(),
            ..Scenario::default()
        };
        assert!(
            !suite.ran().contains(&format!("^{}$", sentence(&own))),
            "step code of {title:?} ran"
        );
    }

    fn ran_and_passed(&self, title: &str) {
        let trial = outcome(self.ran(), &format!("{FEATURE} :: {title}"));
        assert_eq!(trial, ["ok"], "{}", self.output());
        let own = format!("^{title} here$");
        let suite = self.suite.as_ref().expect("a suite");
        let own = if title == CONFINED {
            format!("^{REFUSES}$")
        } else {
            own
        };
        assert!(suite.ran().contains(&own), "{:?}", suite.ran());
    }

    /// The one named refusal of the run: `<place>: error[<name>]: <message>`.
    fn refusal(&self) -> String {
        let out = self.output();
        // A scenario that was not run for the refusal fails under the same
        // name, at its own place: that is its result, not a second refusal.
        let mut lines = out.lines().filter(|l| {
            l.contains("error[") && !l.contains("error[undeclared-need]: this scenario ")
        });
        let line = lines.next().unwrap_or_else(|| panic!("no refusal:\n{out}"));
        assert!(lines.next().is_none(), "one refusal, once:\n{out}");
        line.strip_prefix(PREFIX).unwrap_or(line).to_string()
    }

    /// Whether the refusal is this one, whole, in the form of every refusal.
    fn refused(&self, place: &str, name: &str, words: &str) {
        let line = self.refusal();
        assert!(
            line.starts_with(&format!("{place}: error[{name}]: ")) && line.contains(words),
            "{line}"
        );
    }

    fn manifest(&self) -> String {
        self.suite.as_ref().expect("a suite").manifest_text()
    }

    /// The manifest's row of a scenario of `sandbox.feature`, byte for byte.
    fn row(&self, title: &str, status: &str) {
        let row = format!(
            "{{\"file\":\"sandbox.feature\",\"title\":\"{title}\",\"status\":\"{status}\"}}"
        );
        let text = self.manifest();
        let rows = text.lines().filter(|l| l.contains(&format!("\"{title}\"")));
        assert_eq!(rows.collect::<Vec<_>>(), [row], "{text}\n{}", self.output());
    }

    fn code(&self, code: i32) {
        assert_eq!(self.ran().code, Some(code), "{}", self.output());
    }
}

fn sentence(sc: &Scenario) -> String {
    if sc.title == CONFINED {
        REFUSES.to_string()
    } else {
        format!("{} here", sc.title)
    }
}

/// "The check for "sandbox" answers "maybe"" cannot be written: the check is
/// `Fn() -> bool` (map question 5, reading A). The proof is the compiler's: a
/// project whose `.need(...)` on line 8 has such a check does not build, so
/// the run of its suite is red, names that line, and runs nothing.
fn a_check_that_answers_maybe(suite: &Suite) -> Ran {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = &suite.project.dir;
    fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).expect("copy the lock file");
    suite.project.write(
        "Cargo.toml",
        &format!(
            "[package]\nname = \"maybe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dev-dependencies]\ngherkin-cargo-test = {{ path = {:?} }}\n\n[[test]]\nname = \"needs\"\npath = \"tests/needs/needs.rs\"\nharness = false\n",
            repo.display().to_string()
        ),
    );
    suite.project.write(
        "tests/needs/needs.rs",
        "use gherkin_cargo_test::Features;\n\nfn main() {\n    let f = Features::new(\"features\");\n    // The declaration, on line 8.\n    let why = \"These scenarios start a sandbox.\";\n    let f =\n        f.need(\"sandbox\", why, || \"maybe\");\n    f.run()\n}\n",
    );
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    crate::clean(&mut cmd);
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("CARGO_") || k == "RUSTFLAGS" {
            cmd.env_remove(k.as_ref());
        }
    }
    let out = cmd
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", repo.join("target/host-needs-maybe"))
        .args(["test", "--offline", "--color", "never"])
        .output()
        .expect("run cargo");
    let ran = Ran::of(out);
    assert!(
        ran.stderr.contains("error[E0308]: mismatched types")
            && ran.stderr.contains("expected `bool`, found `&str`"),
        "the type of the check is what refuses it:\n{}",
        ran.stderr
    );
    ran
}

// --- Sentences of more than one feature ------------------------------------------------

fn declared(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^the project declares the need "([^"]+)" once, with its explanation and its check(?:, which answers (yes|no) on this host)?$"#,
        |ctx, a, _| {
            let answer = if a[1].is_empty() { "yes" } else { &a[1] };
            ctx.world.need(&a[0], SANDBOX, answer);
        },
    );
}

fn every_scenario_tagged(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^every scenario of the suite carries a tag naming the need "sandbox"$"#,
        |ctx, _, _| {
            for title in [CONFINED, "a sandboxed run cannot write home"] {
                ctx.world.tag(title, "@needs:sandbox");
            }
        },
    );
}

fn the_suite_runs(reg: &mut StepRegistry<W>) {
    reg.define(
        r"^the suite runs(?: on this host)?(?: in either runner)?$",
        |ctx, _, _| ctx.world.run(&[]),
    );
}

fn a_failure_code(reg: &mut StepRegistry<W>) {
    reg.define(
        r"^the system receives a failure code from the process(?:, as it does (?:when a filter runs nothing|for a project that uses need tags))?$",
        |ctx, _, _| ctx.world.code(101),
    );
}

/// What host-needs.feature and host-skips-in-the-verdict.feature share.
fn shared(reg: &mut StepRegistry<W>) {
    declared(reg);
    the_suite_runs(reg);
    a_failure_code(reg);
    reg.define(
        r#"^the project declares the need "([^"]+)"(?: once,)? at line 8 of its file "needs\.js", with its explanation and its check(?:, which answers (no) on this host)?$"#,
        |ctx, a, _| {
            let answer = if a[1].is_empty() { "yes" } else { &a[1] };
            ctx.world.need(&a[0], SANDBOX, answer);
        },
    );
    reg.define(
        r#"^the scenario "([^"]+)"(?: in "sandbox\.feature")? carries a tag naming (?:the need )?"([^"]+)"$"#,
        |ctx, a, _| ctx.world.tag(&a[0], &format!("@needs:{}", a[1])),
    );
    reg.define(
        r#"^the scenario "([^"]+)" carries no need tag(?: and passes)?$"#,
        |ctx, a, _| {
            ctx.world.scenario(&a[0]);
        },
    );
    reg.define(
        r#"^the scenario "([^"]+)"(?: in "sandbox\.feature")? carries the tag "([^"]+)"$"#,
        |ctx, a, _| ctx.world.tag(&a[0], &a[1]),
    );
    reg.define(
        r"^the system receives a success code from the process$",
        |ctx, _, _| ctx.world.code(0),
    );
    reg.define(
        r#"^the run reports "([^"]+)" as not run on this host$"#,
        |ctx, a, _| {
            ctx.world.reported_unmet(&a[0]);
        },
    );
    reg.define(r#"^the run names "sandbox"$"#, |ctx, _, _| {
        let w = &ctx.world;
        assert!(w.output().contains("\"sandbox\""), "{}", w.output());
    });
}

// --- host-needs.feature -------------------------------------------------------------------

pub fn needs_steps(reg: &mut StepRegistry<W>) {
    shared(reg);
    needs_givens(reg);
    needs_whens(reg);
    needs_thens(reg);
    the_rust_runner(reg);
}

fn needs_givens(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^the scenario "([^"]+)" in "sandbox\.feature" carries, on line 3, (?:a tag naming the need "([^"]+)"|the tag "([^"]+)")$"#,
        |ctx, a, _| {
            let tag = match a[1].as_str() {
                "" => a[2].clone(),
                need => format!("@needs:{need}"),
            };
            ctx.world.tag(&a[0], &tag);
        },
    );
    reg.define(
        r#"^the scenario "([^"]+)" in "sandbox\.feature" has, on line 3, the tag line "([^"]+)"$"#,
        |ctx, a, _| ctx.world.tag(&a[0], &a[1]),
    );
    reg.define(
        r#"^the project declares no need "sandbox"$"#,
        |ctx, _, _| {
            assert!(ctx.world.needs.is_empty());
        },
    );
    reg.define(
        r#"^no scenario carries a tag naming "administrator"$"#,
        |ctx, _, _| {
            ctx.world.scenario(SAVED);
        },
    );
    reg.define(
        r#"^the only scenario whose tag names "administrator" is "([^"]+)", in the feature that "elevated\.test\.js" runs$"#,
        |ctx, a, _| ctx.world.tag(&a[0], "@needs:administrator"),
    );
    reg.define(
        r#"^every scenario of the feature that "counter\.test\.js" runs passes and none of them names "administrator"$"#,
        |ctx, _, _| {
            ctx.world.scenario(SAVED);
        },
    );
    reg.define(
        r"^a project that declares no need and whose feature files carry no need tag$",
        |ctx, _, _| assert!(ctx.world.needs.is_empty()),
    );
    reg.define(r"^every scenario of the suite passes$", |ctx, _, _| {
        ctx.world.scenario(SAVED);
    });
    reg.define(
        r#"^the project declares the need "([^"]+)" once, with the explanation "([^"]+)" and its check, which answers no on this host$"#,
        |ctx, a, _| ctx.world.need(&a[0], &a[1], "no"),
    );
    reg.define(
        r#"^the scenarios "([^"]+)" and "([^"]+)" each carry a tag naming "sandbox"$"#,
        |ctx, a, _| {
            for title in a {
                ctx.world.tag(title, "@needs:sandbox");
            }
        },
    );
    reg.define(
        r#"^the project declares the need "sandbox", at line 8 of its file "needs\.js", with (?:no explanation|the one-word explanation "([^"]+)") and its check$"#,
        |ctx, a, _| ctx.world.need("sandbox", &a[0], "yes"),
    );
    reg.define(
        r#"^its sentence "the sandbox refuses the write" has no step code$"#,
        |ctx, _, _| {
            ctx.world.scenario(CONFINED).unbound = true;
            // Beside a scenario that runs, so that nothing but the missing
            // step code turns the run red.
            ctx.world.scenario(SAVED);
        },
    );
    reg.define(
        r#"^the pattern for its sentence "([^"]+)", `/(.+)/`, is used by that scenario only$"#,
        |ctx, a, _| {
            assert_eq!(a[1], format!("^{}$", a[0]), "the pattern the project binds");
            assert_eq!(a[0], sentence(ctx.world.scenario(CONFINED)));
        },
    );
    reg.define(
        r#"^the feature "Sandboxed runs" carries a tag naming the need "sandbox" and holds 3 scenarios$"#,
        |ctx, _, _| {
            ctx.world.feature_tags = "@needs:sandbox";
            for title in ["one", "two", "three"] {
                ctx.world.scenario(title);
            }
        },
    );
    reg.define(
        r#"^a scenario outline with a three-row examples table carries a tag naming the need "sandbox"$"#,
        |ctx, _, _| ctx.world.outline = true,
    );
    reg.define(
        r#"^the project declares the needs "([^"]+)", "([^"]+)" and "([^"]+)", each once, with its explanation and its check$"#,
        |ctx, a, _| {
            for name in a {
                ctx.world.need(name, SANDBOX, "yes");
            }
        },
    );
    reg.define(
        r#"^the scenario "([^"]+)" carries tags naming "([^"]+)", "([^"]+)" and "([^"]+)"$"#,
        |ctx, a, _| {
            for need in &a[1..] {
                ctx.world.tag(&a[0], &format!("@needs:{need}"));
            }
        },
    );
    reg.define(
        r#"^this host has "([^"]+)" and lacks "([^"]+)" and "([^"]+)"$"#,
        |ctx, a, _| {
            for need in &mut ctx.world.needs {
                need[3] = if need[1] == a[0] { "yes" } else { "no" }.to_string();
            }
        },
    );
    reg.define(
        r#"^the check for "sandbox" raises an error$"#,
        |ctx, _, _| ctx.world.needs[0][3] = "panic no such tool".to_string(),
    );
    reg.define(
        r#"^the check for "sandbox" answers "maybe" instead of yes or no$"#,
        |ctx, _, _| ctx.world.maybe = true,
    );
    reg.define(
        r#"^the project declares "sandbox" a second time, at line 14 of "needs\.js"$"#,
        |ctx, _, _| {
            ctx.world.need("sandbox", SANDBOX, "yes");
            ctx.world.needs[1][0] = "again".to_string();
        },
    );
}

fn needs_whens(reg: &mut StepRegistry<W>) {
    // D139, map question 1, reading A (the narrowest; a question to the
    // owner): one test target runs one whole directory, so a run of one of a
    // project's targets is a full run of its own directory. The declared need
    // is used there, by the feature the other test file runs on a runtime that
    // splits a directory over test files.
    reg.define(
        r#"^a run of the test file "counter\.test\.js" alone ends$"#,
        |ctx, _, _| ctx.world.run(&[]),
    );
    reg.define(
        r#"^a run with a name filter that matches only "([^"]+)" ends$"#,
        |ctx, a, _| {
            // The need no scenario of the whole directory uses would be red
            // in a full run; under the filter it is not judged.
            ctx.world.scenarios.retain(|s| s.title == a[0]);
            ctx.world.run(&[]);
            assert_eq!(ctx.world.ran().code, Some(101), "{}", ctx.world.output());
            ctx.world.run(&[&a[0]]);
        },
    );
    reg.define(r"^a full run of the suite ends$", |ctx, _, _| {
        ctx.world.run(&[])
    });
}

fn needs_thens(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^the run reports "([^"]+)" as not run on this host, giving "([^"]+)" as the reason$"#,
        |ctx, a, _| {
            let line = ctx.world.reported_unmet(&a[0]);
            assert!(line.contains(&format!("It needs {}: ", a[1])), "{line}");
        },
    );
    reg.define(
        r#"^the run shows "([^"]+)" running and passing$"#,
        |ctx, a, _| ctx.world.ran_and_passed(&a[0]),
    );
    reg.define(
        r#"^the run names "sandbox" as a need used in a feature file and not declared by the project$"#,
        |ctx, _, _| {
            let line = ctx.world.refusal();
            assert!(line.contains("the tag @needs:sandbox names the need \"sandbox\", which the needs of \"features\" do not declare."), "{line}");
        },
    );
    reg.define(
        r#"^the message names "sandbox\.feature", line 3$"#,
        |ctx, _, _| {
            ctx.world
                .refused("features/sandbox.feature:3", "undeclared-need", "")
        },
    );
    reg.define(
        r#"^the run names "administrator" as a need declared by the project and used by no feature file$"#,
        |ctx, _, _| {
            let line = ctx.world.refusal();
            assert!(line.contains("the needs of \"features\" declare \"administrator\", and no scenario in \"features\" carries @needs:administrator."), "{line}");
        },
    );
    reg.define(
        r#"^the message names ("needs\.js", line 8(?:, and "needs\.js", line 14)?)$"#,
        |ctx, a, _| {
            let w = &ctx.world;
            if w.maybe {
                // The compiler's own place: `--> tests/needs/needs.rs:8:41`.
                assert_eq!(a[0], "\"needs.js\", line 8");
                let place = w.output().replace('\\', "/");
                assert!(place.contains(&format!("{LINE_8}:")), "{place}");
                return;
            }
            let line = w.refusal();
            match a[0].as_str() {
                "\"needs.js\", line 8" => {
                    assert!(line.starts_with(&format!("{LINE_8}: error[")), "{line}")
                }
                "\"needs.js\", line 8, and \"needs.js\", line 14" => w.refused(
                    LINE_14,
                    "duplicate-need",
                    &format!("the first declaration is at {LINE_8}."),
                ),
                other => panic!("which place is {other}?"),
            }
        },
    );
    reg.define(
        r#"^the reader of the verdict finds no message about "administrator"$"#,
        |ctx, _, _| {
            let w = &ctx.world;
            assert_eq!(times(w.ran(), "administrator"), 0, "{}", w.output());
            w.ran_and_passed(SAVED);
        },
    );
    reg.define(
        r#"^the author sees a refusal that names "([^"]+)" and says how a need tag is written$"#,
        |ctx, a, _| {
            let line = ctx.world.refusal();
            let named = line.contains(&format!("the tag {} looks like a need tag", a[0]))
                || line.contains(&format!("the word {} on this tag line looks", a[0]));
            assert!(named, "{line}");
            assert!(line.contains("Write a need tag as @needs: and the need's name, in lowercase letters, digits and hyphens, beginning with a letter"), "{line}");
        },
    );
    reg.define(
        r#"^the refusal names "sandbox\.feature", line 3$"#,
        |ctx, _, _| {
            ctx.world
                .refused("features/sandbox.feature:3", "near-miss-need-tag", "")
        },
    );
    reg.define(
        r#"^no scenario from "sandbox\.feature" runs$"#,
        |ctx, _, _| {
            let w = &ctx.world;
            assert_eq!(times(w.ran(), FEATURE), 0, "{}", w.output());
            assert_eq!(w.suite.as_ref().expect("a suite").ran(), [""; 0]);
        },
    );
    reg.define(
        r"^the reader of the verdict finds no message about needs$",
        |ctx, _, _| {
            // The tag itself holds the word and is in no message.
            let w = &ctx.world;
            assert_eq!(times(w.ran(), "need"), 0, "{}", w.output());
            assert_eq!(times(w.ran(), "unmet"), 0, "{}", w.output());
            w.ran_and_passed(SAVED);
        },
    );
    reg.define(
        r"^the reader of the verdict sees each of the two scenarios reported by name as not run on this host$",
        |ctx, _, _| {
            assert_eq!(ctx.world.scenarios.len(), 2);
            for sc in &ctx.world.scenarios {
                ctx.world.reported_unmet(&sc.title);
            }
        },
    );
    reg.define(
        r#"^beside each of them the reader sees "([^"]+)" and "([^"]+)"$"#,
        |ctx, a, _| {
            for sc in &ctx.world.scenarios {
                let line = ctx.world.reported_unmet(&sc.title);
                assert!(
                    line.ends_with(&format!(" It needs {}: {}", a[0], a[1])),
                    "{line}"
                );
            }
        },
    );
    reg.define(
        r#"^the project's author sees a refusal naming "sandbox" and saying a need must be explained in a sentence$"#,
        |ctx, _, _| {
            let line = ctx.world.refusal();
            assert!(line.contains("error[unexplained-need]: the need \"sandbox\" "), "{line}");
            assert!(line.contains("Explain it in a sentence, such as"), "{line}");
        },
    );
    reg.define(r#"^the refusal names "needs\.js", line 8$"#, |ctx, _, _| {
        ctx.world.refused(LINE_8, "unexplained-need", "")
    });
    reg.define(
        r#"^the run names "the sandbox refuses the write" as a sentence with no step code$"#,
        |ctx, _, _| no_step_code(&ctx.world),
    );
    reg.define(
        r"^the run does not name `/(.+)/` as a definition no scenario uses$",
        |ctx, a, _| {
            let w = &ctx.world;
            assert_eq!(times(w.ran(), &a[0]), 0, "{}", w.output());
            assert_eq!(
                times(w.ran(), "unused step definition"),
                0,
                "{}",
                w.output()
            );
            w.did_not_run(CONFINED);
        },
    );
    reg.define(
        r#"^the run reports all 3 scenarios of "Sandboxed runs" as not run on this host$"#,
        |ctx, _, _| {
            for title in ["one", "two", "three"] {
                ctx.world.reported_unmet(title);
            }
        },
    );
    reg.define(
        r"^the run reports all 3 rows of the outline as not run on this host$",
        |ctx, _, _| {
            for row in ["run 1 [1]", "run 2 [2]", "run 3 [3]"] {
                ctx.world.reported_unmet(row);
            }
            assert_eq!(ctx.world.suite.as_ref().expect("a suite").ran(), [""; 0]);
        },
    );
    reg.define(
        r#"^the run names "([^"]+)" and "([^"]+)" as the needs this host lacks, and not "([^"]+)"$"#,
        |ctx, a, _| {
            let title = ctx.world.scenarios[0].title.clone();
            let line = ctx.world.reported_unmet(&title);
            assert!(line.contains(&format!("It needs {}: ", a[0])), "{line}");
            assert!(line.contains(&format!("It needs {}: ", a[1])), "{line}");
            assert!(!line.contains(&format!("It needs {}: ", a[2])), "{line}");
        },
    );
    reg.define(
        r#"^the run neither runs "([^"]+)" nor reports it as not run on this host$"#,
        |ctx, a, _| {
            let w = &ctx.world;
            assert_eq!(w.unmet_line(&a[0]), None, "{}", w.output());
            assert_eq!(times(w.ran(), &a[0]), 0, "no trial of it: {}", w.output());
            w.did_not_run(&a[0]);
        },
    );
}

/// A binding guard's words are of 0.12.0 and differ between the runners (D79:
/// not changed here). What both say: the scenario's sentence, as a step to
/// bind, under "unbound steps would register as".
fn no_step_code(w: &W) {
    let out = w.output();
    assert!(out.contains("unbound steps would register as "), "{out}");
    assert!(out.contains(&format!("\n// {REFUSES}\n")), "{out}");
    assert_eq!(w.unmet_line(CONFINED), None, "{out}");
}

/// The two scenarios that compare the runners (D40): against the JavaScript
/// runner's own output for the same feature files, which is vendored
/// (tests/fixtures/host-needs/sibling.txt).
fn the_rust_runner(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^the same feature files, with the scenario "([^"]+)" tagged with the need "sandbox", run by each runner$"#,
        |ctx, a, _| {
            ctx.world.tag(&a[0], "@needs:sandbox");
            ctx.world.scenario(SAVED);
        },
    );
    reg.define(
        r#"^each project declares "sandbox" once, with its explanation and its check, which answers no on this host$"#,
        |ctx, _, _| ctx.world.need("sandbox", SANDBOX, "no"),
    );
    reg.define(r"^each runner runs the suite on this host$", |ctx, _, _| {
        ctx.world.run(&[])
    });
    reg.define(
        r#"^both runners report "([^"]+)" as not run on this host in the same words$"#,
        |ctx, a, _| {
            let line = ctx.world.reported_unmet(&a[0]);
            assert_eq!(format!("{PREFIX}{line}"), sibling("unmet"));
        },
    );
    reg.define(
        r#"^a reader of each runner's manifest finds the status "unmet" in the row of "([^"]+)"$"#,
        |ctx, a, _| {
            ctx.world.row(&a[0], "unmet");
            assert!(ctx.world.manifest().contains(&sibling("manifest")));
        },
    );
    reg.define(
        r"^a suite for the Rust runner in which (.+)$",
        |ctx, a, _| {
            let w = &mut ctx.world;
            // Beside a scenario that runs, but in the case that is about none.
            let alone = a[0].starts_with("every scenario");
            let unused = a[0].starts_with("the project declares \"administrator\"");
            w.tag(CONFINED, if unused { "" } else { "@needs:sandbox" });
            if !alone {
                w.scenario(SAVED);
            }
            match a[0].as_str() {
                x if x.ends_with("the project declares no need \"sandbox\"") => {}
                _ if unused => w.need("administrator", "Only an administrator may do this.", "yes"),
                x if x.contains("with no explanation") => w.need("sandbox", "", "yes"),
                x if x.contains("raises an error") => {
                    w.need("sandbox", SANDBOX, "panic no such tool")
                }
                x if x.contains("has no step code") => {
                    w.need("sandbox", SANDBOX, "no");
                    w.scenario(CONFINED).unbound = true;
                }
                _ if alone => w.need("sandbox", SANDBOX, "no"),
                other => panic!("which world is {other}?"),
            }
        },
    );
    reg.define(
        r"^(.+), in the same words as the JavaScript runner$",
        |ctx, a, _| {
            let w = &ctx.world;
            w.code(101);
            let out = &a[0];
            let case = match out {
                x if x.contains("as used and not declared") => "an undeclared need",
                x if x.contains("as declared and not used") => "an unused need",
                x if x.contains("sees the declaration refused") => "a need with no explanation",
                x if x.contains("as a need this host lacks") => "no scenario this host can run",
                x if x.contains("as a sentence with no step code") => {
                    // NOT THE SAME WORDS, declared: the guard's text is of
                    // 0.12.0 in both runners, says how each registers such a
                    // scenario and how each project lists it, and D79 leaves it
                    // as it is. What differs is pinned here; a question to the
                    // owner in the hand-over of unit G.
                    no_step_code(w);
                    let theirs = sibling("missing step code")
                        .replace("as TODO (passing)", "as ignored (reported green)")
                        .replace("add 'sandbox' to wip:", "mark 'sandbox' as .wip():");
                    assert!(w.output().contains(&theirs), "{theirs}\n{}", w.output());
                    return;
                }
                x if x.ends_with("the run names \"sandbox\"") => "a check that raises an error",
                other => panic!("which outcome is {other}?"),
            };
            let line = sibling(case);
            assert_eq!(w.refusal(), line.strip_prefix(PREFIX).unwrap_or(&line));
        },
    );
}

// --- host-skips-in-the-verdict.feature ---------------------------------------------------------

pub fn skips_steps(reg: &mut StepRegistry<W>) {
    shared(reg);
    every_scenario_tagged(reg);
    skips_givens(reg);
    skips_whens(reg);
    skips_thens(reg);
}

fn skips_givens(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^the scenarios "([^"]+)" and "([^"]+)" carry no need tag and pass$"#,
        |ctx, a, _| {
            for title in a {
                ctx.world.scenario(title);
            }
        },
    );
    reg.define(
        r#"^the scenario "([^"]+)" carries a tag naming the need "([^"]+)" and the tag "([^"]+)"$"#,
        |ctx, a, _| ctx.world.tag(&a[0], &format!("@needs:{} {}", a[1], a[2])),
    );
    reg.define(r"^the scenario's steps fail when they run$", |ctx, _, _| {
        ctx.world.scenario(CONFINED).fails = true
    });
    reg.define(
        r"^a project whose feature files carry no need tag$",
        |ctx, _, _| {
            ctx.world.scenario(SAVED);
        },
    );
    reg.define(
        r#"^one of its scenarios carries the tag "@skip" and the others pass$"#,
        |ctx, _, _| ctx.world.tag("a reset is skipped", "@skip"),
    );
    reg.define(
        r"^one of its feature files holds the line separator `U\+2028` in a step$",
        |ctx, _, _| ctx.world.line_separator = true,
    );
    reg.define(
        r"^the project tells the runner, in its test file, that this host is expected to have everything its scenarios need$",
        |ctx, _, _| ctx.world.every_need_met = true,
    );
    reg.define(
        r#"^the project declares the needs "([^"]+)" and "([^"]+)", each once, with its explanation and its check, and both checks answer yes on this host$"#,
        |ctx, a, _| {
            for name in a {
                ctx.world.need(name, SANDBOX, "yes");
            }
        },
    );
    reg.define(
        r#"^the scenario "([^"]+)" carries a tag naming "([^"]+)" and the scenario "([^"]+)" carries a tag naming "([^"]+)"$"#,
        |ctx, a, _| {
            ctx.world.tag(&a[0], &format!("@needs:{}", a[1]));
            ctx.world.tag(&a[2], &format!("@needs:{}", a[3]));
        },
    );
}

fn skips_whens(reg: &mut StepRegistry<W>) {
    reg.define(
        r"^(?:a full run ends on this host|the project's full run ends on 0\.13\.0)$",
        |ctx, _, _| ctx.world.full_run(),
    );
    reg.define(r"^the project's suite runs on 0\.13\.0$", |ctx, _, _| {
        ctx.world.run(&[])
    });
    reg.define(
        r#"^a full run ends on a host that has "sandbox" and another on a host that lacks it$"#,
        |ctx, _, _| {
            for answer in ["yes", "no"] {
                let w = &mut ctx.world;
                w.needs[0][3] = answer.to_string();
                w.full_run();
                w.code(0);
                let text = w.manifest();
                w.manifests.push(text);
            }
        },
    );
    reg.define(r"^a reader compares the two manifests$", |ctx, _, _| {
        assert_eq!(ctx.world.manifests.len(), 2);
    });
    reg.define(
        r#"^the suite runs with a name filter that matches only "([^"]+)"$"#,
        |ctx, a, _| ctx.world.run(&[&a[0]]),
    );
}

fn skips_thens(reg: &mut StepRegistry<W>) {
    reg.define(
        r#"^a reader of the manifest finds a row for "([^"]+)" with three fields: the file, the title, and the status "([^"]+)"$"#,
        |ctx, a, _| ctx.world.row(&a[0], &a[1]),
    );
    reg.define(
        r#"^the row of "([^"]+)" has the status "([^"]+)"$"#,
        |ctx, a, _| ctx.world.row(&a[0], &a[1]),
    );
    reg.define(
        r#"^a reader of the manifest finds the row of "([^"]+)" with the status "([^"]+)"$"#,
        |ctx, a, _| ctx.world.row(&a[0], &a[1]),
    );
    reg.define(
        r#"^a reader of the manifest finds its row with the status "unmet"$"#,
        |ctx, _, _| ctx.world.row(CONFINED, "unmet"),
    );
    reg.define(
        r#"^the reader finds them different only in the row of "([^"]+)", which has the status "unmet" on the host that lacks "sandbox"$"#,
        |ctx, a, _| {
            let [has, lacks] = &ctx.world.manifests[..] else {
                panic!("two manifests");
            };
            let differ: Vec<(&str, &str)> = has
                .lines()
                .zip(lacks.lines())
                .filter(|(x, y)| x != y)
                .collect();
            assert_eq!(has.lines().count(), lacks.lines().count());
            let row = |status: &str| format!("{{\"file\":\"sandbox.feature\",\"title\":\"{}\",\"status\":\"{status}\"}}", a[0]);
            assert_eq!(differ, [(row("passed").as_str(), row("unmet").as_str())]);
        },
    );
    reg.define(
        r#"^the reader of the verdict sees the message name "sandbox" as a need this host lacks$"#,
        |ctx, _, _| {
            let line = ctx.world.refusal();
            assert!(
                line.starts_with("error[all-unmet]: no scenario ran in \"features\""),
                "{line}"
            );
            assert!(
                line.contains(" scenario(s) need what this host lacks (sandbox)"),
                "{line}"
            );
            // The words of the JavaScript runner for the same filter.
            if line.contains("under the name filter") {
                assert_eq!(format!("{PREFIX}{line}"), sibling("a name filter"));
            }
        },
    );
    reg.define(
        r#"^the reader of the verdict sees "([^"]+)" reported by name with the need "([^"]+)"$"#,
        |ctx, a, _| {
            let line = ctx.world.reported_unmet(&a[0]);
            assert!(line.contains(&format!("It needs {}: ", a[1])), "{line}");
        },
    );
    reg.define(
        r#"^a reader of the manifest finds rows for all three scenarios, the row of "([^"]+)" with the status "unmet" and the other two with the status "passed"$"#,
        |ctx, a, _| {
            let w = &ctx.world;
            assert_eq!(w.manifest().lines().count(), 1 + 3, "{}", w.manifest());
            for sc in &w.scenarios {
                w.row(&sc.title, if sc.title == a[0] { "unmet" } else { "passed" });
            }
        },
    );
    reg.define(
        r#"^a reader of the manifest finds in every row a status that 0\.12\.1 also writes, and in no row the status "unmet"$"#,
        |ctx, _, _| {
            let text = ctx.world.manifest();
            let rows: Vec<&str> = text.lines().skip(1).collect();
            assert_eq!(rows.len(), 2, "{text}");
            for row in rows {
                let known = ["passed", "failed", "skipped", "todo", "unbound"]
                    .iter()
                    .any(|s| row.ends_with(&format!("\"status\":\"{s}\"}}")));
                assert!(known, "{row}");
            }
        },
    );
    reg.define(
        r#"^the row of the "@skip" scenario reads "skipped"$"#,
        |ctx, _, _| ctx.world.row("a reset is skipped", "skipped"),
    );
    reg.define(
        r"^the reader of the verdict sees no message about host needs$",
        |ctx, _, _| {
            let w = &ctx.world;
            w.code(0);
            assert_eq!(times(w.ran(), "need"), 0, "{}", w.output());
            assert_eq!(times(w.ran(), "unmet"), 0, "{}", w.output());
            assert_eq!(w.ran().said(), [""; 0], "{}", w.output());
        },
    );
    reg.define(
        r"^the reader of the verdict sees the feature file refused$",
        |ctx, _, _| {
            ctx.world
                .refused("features/ledger.feature:3", "invisible-character", "U+2028")
        },
    );
    reg.define(
        r#"^the run shows both "([^"]+)" and "([^"]+)" running$"#,
        |ctx, a, _| {
            for title in a {
                ctx.world.ran_and_passed(title);
            }
        },
    );
    reg.define(
        r"^the run reports no scenario as not run on this host$",
        |ctx, _, _| {
            let w = &ctx.world;
            w.code(0);
            assert_eq!(times(w.ran(), "not run on this host"), 0, "{}", w.output());
            assert!(w.output().contains("; 0 ignored;"), "{}", w.output());
        },
    );
    reg.define(
        r#"^the message names "needs\.js", line 8, as the declaration whose check answered no$"#,
        |ctx, _, _| {
            ctx.world.refused(
                LINE_8,
                "host-lacks-need",
                "the check of the need \"sandbox\" answered no.",
            )
        },
    );
}

// --- rulings-of-2026-12-03.feature, the row of D165 -------------------------------------------------

pub fn rulings_steps(reg: &mut StepRegistry<W>) {
    declared(reg);
    every_scenario_tagged(reg);
    the_suite_runs(reg);
    a_failure_code(reg);
    reg.define(
        r"^a manifest from an earlier full run is on disk$",
        |ctx, _, _| ctx.world.earlier_manifest = true,
    );
    reg.define(
        r"^a reader of the manifest finds the earlier manifest byte-for-byte as it was$",
        |ctx, _, _| {
            let w = &ctx.world;
            assert_eq!(w.manifest(), OLDER);
            let dir = &w.suite.as_ref().expect("a suite").project.dir;
            assert!(!dir.join(format!("{MANIFEST}.pending")).exists());
        },
    );
}

// --- how-a-refusal-arrives.feature, the @D71 rows about a need ---------------------------------------

/// The @D71 rows of a need, every step, the release notes among them
/// (`notes`), as `prove_d71_rows` proves the rows of units A and D: the
/// outline stays held by its one title.
pub fn prove_d71_rows() -> usize {
    let mut reg: StepRegistry<(W, &'static str)> = StepRegistry::new();
    reg.define(
        r"^a suite for either runner that holds (.+)$",
        |ctx, a, _| {
            let (w, name) = &mut ctx.world;
            w.scenario(SAVED);
            w.tag(CONFINED, "@needs:sandbox");
            let need = |answer: &str| ["need", "sandbox", SANDBOX, answer].map(str::to_string);
            *name = match a[0].as_str() {
                "a need tag naming a need the project has not declared" => "undeclared-need",
                "a need declared with no explanation" => {
                    w.need("sandbox", "", "yes");
                    "unexplained-need"
                }
                "a need whose check raises an error" => {
                    w.needs = vec![need("panic no such tool")];
                    "undecided-need"
                }
                "a tag that is nearly a need tag" => {
                    w.tag(CONFINED, "@need:sandbox");
                    "near-miss-need-tag"
                }
                "a need declared a second time" => {
                    w.needs = vec![need("yes"), need("yes")];
                    "duplicate-need"
                }
                "a host said to have every need that lacks one" => {
                    w.needs = vec![need("no")];
                    w.every_need_met = true;
                    "host-lacks-need"
                }
                "a need tag on every scenario, where this host lacks the need" => {
                    w.needs = vec![need("no")];
                    w.tag(SAVED, "@needs:sandbox");
                    "all-unmet"
                }
                other => panic!("which suite is {other}?"),
            };
        },
    );
    reg.define(r"^the suite runs$", |ctx, _, _| ctx.world.0.run(&[]));
    reg.define(
        r"^the step author sees the refusal's short fixed name in its message$",
        |ctx, _, _| {
            let (w, name) = &ctx.world;
            w.code(101);
            assert!(
                w.refusal().contains(&format!("error[{name}]: ")),
                "{}",
                w.refusal()
            );
        },
    );
    reg.define_exact(crate::notes::STEP, |ctx, _, _| {
        crate::notes::upgrade_section_names(&ctx.world.0.refusal());
    });
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scope/0.13/features/how-a-refusal-arrives.feature");
    let text = fs::read_to_string(&path).expect("read the feature");
    let parsed = parse_feature(&text, "how-a-refusal-arrives.feature").expect("parses");
    let rows: Vec<_> = parsed
        .scenarios
        .iter()
        .filter(|s| {
            s.name
                .starts_with("A refusal added in 0.13.0 carries its short fixed name: ")
        })
        .filter(|s| s.steps[0].text.starts_with("a suite for either runner "))
        .filter(|s| s.name.contains("need"))
        .collect();
    assert_eq!(rows.len(), 7, "the rows about a need");
    for row in &rows {
        assert_eq!(row.steps.last().expect("steps").text, crate::notes::STEP);
        if let Err(e) = execute_steps(&row.steps, &reg, Default::default()) {
            panic!("the D71 row {:?} failed:\n{e}", row.name);
        }
    }
    rows.len()
}
