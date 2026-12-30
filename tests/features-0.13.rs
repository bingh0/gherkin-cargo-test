// The 0.13.0 contract, bound as it is built: scope/0.13/features (the 16
// feature files, copied byte for byte from the JavaScript runner's repository)
// run with this runner. `cargo test --test features-0-13` (a crate name
// cannot hold the dot of the file's name).
//
// The wip register below is the build's debt register: every feature, or
// scenario, not bound here. A unit that binds a scenario takes its entry out
// in the same change; the runner turns the target red for an entry whose
// scenario has become fully bound, and for an unbound scenario with no entry.
// A whole feature is held by its basename; a feature some of whose scenarios
// are of the other kind, or bound, is held scenario by scenario (by source
// title: an outline's title covers every row). The groups follow
// scope/0.13/map/*.md: a row the map calls NOT-APPLICABLE is the JavaScript
// runner's; every other group says beside it why it is held.
//
// A scenario whose When runs a suite runs it as a child process: this binary
// again, in sub-run mode (`GCT_FEATURES_013_CHILD`), with a feature folder in
// the system's temporary folder and the definitions the Given wrote. A
// refusal on record ends the run of the process that holds it, so it can only
// be observed from outside.
//
// No manifest is asked for in this target yet: a later unit decides where
// gct's 0.13 manifest lives.

use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "features-0.13/characters.rs"]
mod characters;
#[path = "features-0.13/early.rs"]
mod early;
#[path = "evidence/evidence.rs"]
mod evidence;
#[path = "features-0.13/host.rs"]
mod host;
#[path = "needs/needs.rs"]
mod needs;
#[path = "features-0.13/notes.rs"]
mod notes;
#[path = "supervised/project.rs"]
mod project;
#[path = "needs/suite.rs"]
mod suite;

use gherkin_cargo_test::{execute_steps, parse_feature, Features, StepRegistry};

use evidence::Command;

const CHILD_VAR: &str = "GCT_FEATURES_013_CHILD";
const SELF_SRC: &str = include_str!("features-0.13.rs");
const TAIL: &str = "The pattern may still be correct; it is refused because the check reads how a pattern is written, never what it means.";

// --- Sub-runs -----------------------------------------------------------------

/// A definition a Given wrote: a regex pattern, or an exact string.
#[derive(Clone, Debug)]
enum Def {
    Pattern(String),
    Exact(String),
}

/// What a sub-run showed.
#[derive(Default)]
struct SubRun {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    /// Sentence -> the definitions (1-based) whose code ran for it.
    ran: Vec<(String, usize)>,
    /// The folder of the run, kept until the scenario is over.
    _folder: Option<evidence::Folder>,
}

impl SubRun {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }

    /// The whole-sentence refusal's line, if the run printed one.
    fn refusal(&self) -> Option<String> {
        self.all()
            .lines()
            .find(|l| {
                l.contains(": error[whole-sentence]: ") || l.starts_with("error[whole-sentence]: ")
            })
            .map(str::to_string)
    }
}

/// The line of this file that carries `// marker: <name>`.
fn marker(name: &str) -> u32 {
    let tag = format!("// marker: {name}");
    let at = SELF_SRC
        .lines()
        .position(|l| l.trim_end().ends_with(&tag) && !l.contains("format!"))
        .unwrap_or_else(|| panic!("no line carries {tag}"));
    at as u32 + 1
}

static RUNS: AtomicUsize = AtomicUsize::new(0);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "gct-features-013-{}-{}-{name}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create the scratch folder");
    evidence::folder(&dir);
    dir
}

/// The child's environment: nothing inherited that changes its output.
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

fn spec_text(dir: &Path, record: &Path, defs: &[Def]) -> String {
    let mut spec = format!("{}\n{}\n", dir.display(), record.display());
    for d in defs {
        match d {
            Def::Pattern(p) => spec.push_str(&format!("P\t{p}\n")),
            Def::Exact(t) => spec.push_str(&format!("E\t{t}\n")),
        }
    }
    spec
}

fn spawn(mode: &str, spec: &Path) -> std::process::Output {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    clean(&mut cmd);
    cmd.current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(CHILD_VAR, format!("{mode}|{}", spec.display()))
        .args(["--test-threads", "1"]);
    cmd.output().expect("spawn the sub-run")
}

/// Run `defs` against a feature that holds one scenario per sentence.
fn sub_run(defs: &[Def], sentences: &[String]) -> SubRun {
    let dir = scratch("run");
    let features = dir.join("features");
    fs::create_dir_all(&features).expect("mkdir");
    let mut text = String::from("Feature: Whole sentence\n");
    for (i, s) in sentences.iter().enumerate() {
        text.push_str(&format!("\n  Scenario: sentence {i}\n    Given {s}\n"));
    }
    fs::write(features.join("whole-sentence.feature"), text).expect("write the feature");
    let record = dir.join("ran");
    fs::write(&record, "").expect("write the record");
    let spec = dir.join("spec");
    fs::write(&spec, spec_text(&features, &record, defs)).expect("write the spec");
    let out = spawn("run", &spec);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    // One step per scenario, one test thread: the k-th line of the record is
    // the code that ran for the k-th scenario that ran.
    // libtest-mimic pads the kind and the name: `test [kind] name ... ok`.
    let ran_scenarios: Vec<usize> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("test "))
        .map(str::trim_start)
        .filter(|l| !l.starts_with('[') && !l.ends_with("ignored"))
        .filter_map(|l| l.strip_prefix("Whole sentence :: sentence "))
        .filter_map(|l| l.split(' ').next()?.parse().ok())
        .collect();
    let defs_ran: Vec<usize> = fs::read_to_string(&record)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.parse().ok())
        .collect();
    assert_eq!(
        ran_scenarios.len(),
        defs_ran.len(),
        "each scenario that ran ran one definition:\n{stdout}"
    );
    let ran = ran_scenarios
        .iter()
        .zip(defs_ran)
        .map(|(&i, d)| (sentences[i].clone(), d))
        .collect();
    SubRun {
        code: out.status.code(),
        stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        ran,
        _folder: Some(evidence::Folder(dir)),
    }
}

/// What a bare registry binds after a refused definition whose panic was
/// caught: each probe, and whether it is bound.
fn probe_bound(pattern: &str, probes: &[String]) -> Vec<(String, bool)> {
    let dir = scratch("probe");
    let spec = dir.join("spec");
    let mut text = spec_text(
        &dir,
        &dir.join("unused"),
        &[Def::Pattern(pattern.to_string())],
    );
    for p in probes {
        text.push_str(&format!("S\t{p}\n"));
    }
    fs::write(&spec, text).expect("write the spec");
    let out = spawn("probe", &spec);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let _until_the_end = evidence::Folder(dir);
    probes
        .iter()
        .map(|p| {
            let line = format!("probe {p}: ");
            let bound = stdout
                .lines()
                .find_map(|l| l.strip_prefix(&line))
                .unwrap_or_else(|| panic!("the probe child named {p:?}:\n{stdout}"));
            (p.clone(), bound == "bound")
        })
        .collect()
}

/// Sub-run mode: run the spec's definitions, as a project's test target would.
fn child_mode() {
    let Some(value) = std::env::var_os(CHILD_VAR) else {
        return;
    };
    let value = value.to_string_lossy().into_owned();
    let (mode, spec) = value.split_once('|').unwrap_or((value.as_str(), ""));
    let Ok(spec) = fs::read_to_string(spec) else {
        eprintln!("features-0.13: {CHILD_VAR}={value:?} names no spec a parent wrote; unset it");
        exit(3);
    };
    let mut lines = spec.lines();
    let dir = PathBuf::from(lines.next().unwrap_or_default());
    let record = PathBuf::from(lines.next().unwrap_or_default());
    let mut defs = Vec::new();
    let mut probes = Vec::new();
    let mut stems = Vec::new();
    let mut manifest = None;
    for l in lines {
        match l.split_once('\t') {
            Some(("D", stem)) => stems.push(stem.to_string()),
            Some(("M", path)) => manifest = Some(PathBuf::from(path)),
            Some(("P", p)) => defs.push(Def::Pattern(p.to_string())),
            Some(("E", t)) => defs.push(Def::Exact(t.to_string())),
            Some(("S", s)) => probes.push(s.to_string()),
            _ => {}
        }
    }
    match mode {
        "run" => Features::new(&dir)
            .feature("whole-sentence", move |reg: &mut StepRegistry<()>| {
                for (i, d) in defs.iter().enumerate() {
                    let record = record.clone();
                    let code =
                        move |_: &mut gherkin_cargo_test::Ctx<()>,
                              _: &[String],
                              _: Option<&gherkin_cargo_test::DataTable>| {
                            let mut ran = fs::read_to_string(&record).unwrap_or_default();
                            ran.push_str(&format!("{}\n", i + 1));
                            fs::write(&record, ran).expect("write the record");
                        };
                    match d {
                        Def::Pattern(p) => {
                            reg.define(p, code); // marker: define
                        }
                        Def::Exact(t) => {
                            reg.define_exact(t, code);
                        }
                    }
                }
            })
            .run(),
        "names" => {
            let mut features = Features::new(&dir);
            for stem in stems {
                let record = record.clone();
                features = features.feature(&stem.clone(), move |reg: &mut StepRegistry<()>| {
                    let (record, stem) = (record.clone(), stem.clone());
                    reg.define_exact("a total is shown", move |_, _, _| {
                        let mut ran = fs::read_to_string(&record).unwrap_or_default();
                        ran.push_str(&format!("{stem}\n"));
                        fs::write(&record, ran).expect("write the record");
                    });
                });
            }
            if let Some(path) = manifest {
                features = features.manifest(path);
            }
            features.run()
        }
        "probe" => {
            let mut reg: StepRegistry<()> = StepRegistry::new();
            for d in &defs {
                if let Def::Pattern(p) = d {
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        reg.define(p, |_, _, _| {});
                    }));
                }
            }
            for p in &probes {
                let bound = if reg.find(p).is_some() {
                    "bound"
                } else {
                    "none"
                };
                println!("probe {p}: {bound}");
            }
            exit(0)
        }
        other => {
            eprintln!("features-0.13: unknown sub-run mode {other:?}");
            exit(3);
        }
    }
}

// --- feature-names.feature (unit D: names that collide) -------------------------

/// A folder of feature files the names sub-run holds: file name, feature
/// name, scenario title. Every scenario is one step, "a total is shown",
/// which the child's definer for the file records by stem.
type NameFile = (&'static str, &'static str, &'static str);

/// What a names sub-run showed.
struct NamesRun {
    code: Option<i32>,
    output: String,
    /// What the child wrote to the standard output and the standard error, apart.
    stdout: String,
    stderr: String,
    /// The stems whose step code ran.
    ran: Vec<String>,
    /// The manifest file's text after the run, if there is one.
    manifest: Option<String>,
    /// The folder of the run, kept until the scenario is over.
    _folder: evidence::Folder,
}

impl NamesRun {
    /// The refusal lines the run printed for `name`: the framed text, whole.
    fn refusals(&self, name: &str) -> Vec<String> {
        Self::lines_of(&self.output, name)
    }

    /// The refusal lines for `name` in one stream. A line printed twice is
    /// counted twice (second read, claim 8.1: no deduplication).
    fn lines_of(stream: &str, name: &str) -> Vec<String> {
        let tag = format!("error[{name}]: ");
        stream
            .lines()
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| l.contains(&tag))
            .map(str::to_string)
            .collect()
    }

    /// The names of the trials that ran a scenario: `test <name> ... ok`.
    fn trial_names(&self) -> Vec<String> {
        self.output
            .lines()
            .filter_map(|l| l.strip_prefix("test "))
            .map(str::trim_start)
            .filter_map(|l| l.rsplit_once(" ..."))
            .map(|(n, _)| n.trim_end().to_string())
            .collect()
    }
}

/// The feature file `file` of a names folder: line 1 the feature, line 3 the
/// scenario.
fn name_file_text(feature: &str, title: &str) -> String {
    // A title written "@skip <title>" is a parked scenario.
    let (tag, title) = title
        .strip_prefix("@skip ")
        .map_or(("", title), |title| ("  @skip\n", title));
    format!("Feature: {feature}\n\n{tag}  Scenario: {title}\n    Given a total is shown\n")
}

/// Run a folder under the runner as a child process, from the scratch folder
/// (so the places read `features/<file>`), with extra harness `args` and, if
/// `older` is given, a manifest asked for in the scratch folder that already
/// holds that text.
fn names_run(files: &[NameFile], args: &[&str], older: Option<&str>) -> NamesRun {
    let dir = scratch("names");
    let features = dir.join("features");
    fs::create_dir_all(&features).expect("mkdir");
    let mut spec = format!("features\n{}\n", dir.join("ran").display());
    for (file, feature, title) in files {
        fs::write(features.join(file), name_file_text(feature, title)).expect("write the feature");
        let stem = file.strip_suffix(".feature").expect("a feature file");
        spec.push_str(&format!("D\t{stem}\n"));
    }
    let manifest = dir.join("manifest.json");
    if let Some(text) = older {
        fs::write(&manifest, text).expect("write the older manifest");
        spec.push_str(&format!("M\t{}\n", manifest.display()));
    }
    fs::write(dir.join("ran"), "").expect("write the record");
    fs::write(dir.join("spec"), spec).expect("write the spec");
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    clean(&mut cmd);
    cmd.current_dir(&dir)
        .env(CHILD_VAR, format!("names|{}", dir.join("spec").display()))
        .args(["--test-threads", "1"])
        .args(args);
    let out = cmd.output().expect("spawn the names sub-run");
    NamesRun {
        code: out.status.code(),
        output: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        ran: fs::read_to_string(dir.join("ran"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect(),
        manifest: fs::read_to_string(&manifest).ok(),
        _folder: evidence::Folder(dir),
    }
}

/// The folders the two refusals are proved on.
const SAME_FEATURE_NAME: [NameFile; 2] = [
    ("counter.feature", "Counter", "a total is shown"),
    ("tally.feature", "Counter", "tallies add up"),
];
const SAME_TEST_NAME: [NameFile; 2] = [
    ("counter.feature", "Counter", "totals :: a total is shown"),
    ("totals.feature", "Counter :: totals", "a total is shown"),
];

#[derive(Default)]
struct Nm {
    files: Vec<NameFile>,
    run: Option<NamesRun>,
}

impl Nm {
    fn run(&self) -> &NamesRun {
        self.run.as_ref().expect("the suite has run")
    }
}

fn feature_names_steps(reg: &mut StepRegistry<Nm>) {
    reg.define(
        r#"^the folder "features" holds "counter\.feature", declaring the feature "Counter", and "ledger\.feature", declaring the feature "Ledger"$"#,
        |ctx, _, _| {
            ctx.world.files = vec![
                ("counter.feature", "Counter", ""),
                ("ledger.feature", "Ledger", ""),
            ];
        },
    );
    reg.define(
        r#"^each of the two files holds a scenario titled "a total is shown"$"#,
        |ctx, _, _| {
            for f in &mut ctx.world.files {
                f.2 = "a total is shown";
            }
        },
    );
    reg.define(
        r#"^the folder "features" holds "counter\.feature", declaring the feature "Counter", with a scenario titled "totals :: a total is shown"$"#,
        |ctx, _, _| ctx.world.files = vec![SAME_TEST_NAME[0]],
    );
    reg.define(
        r#"^the folder holds "totals\.feature", declaring the feature "Counter :: totals", with a scenario titled "a total is shown"$"#,
        |ctx, _, _| ctx.world.files.push(SAME_TEST_NAME[1]),
    );
    reg.define(
        r#"^the folder "features" holds "counter\.feature" and "tally\.feature", each declaring the feature "Counter"$"#,
        |ctx, _, _| ctx.world.files = SAME_FEATURE_NAME.to_vec(),
    );
    reg.define(r"^the suite runs(?: in either runner)?$", |ctx, _, _| {
        let w = &mut ctx.world;
        w.run = Some(names_run(&w.files, &[], None));
    });
    reg.define(
        r#"^the reader of the verdict sees two different test names for the two scenarios, one naming "Counter" and one naming "Ledger"$"#,
        |ctx, _, _| {
            let r = ctx.world.run();
            assert_eq!(r.code, Some(0), "the suite passes:\n{}", r.output);
            let mut names = r.trial_names();
            names.retain(|n| n.ends_with(":: a total is shown"));
            names.sort();
            assert_eq!(
                names,
                ["Counter :: a total is shown", "Ledger :: a total is shown"],
                "{}",
                r.output
            );
        },
    );
    reg.define(
        r"^the system receives a failure code from the process$",
        |ctx, _, _| {
            let r = ctx.world.run();
            assert_eq!(r.code, Some(101), "{}", r.output);
        },
    );
    reg.define(
        r#"^the author sees a refusal that names both scenarios, "counter\.feature" and "totals\.feature", and the line of each$"#,
        |ctx, _, _| {
            // Whole text, the files in code-point order, the lines the
            // fixture's scenarios stand on (line 3 of each file).
            assert_eq!(
                ctx.world.run().refusals("duplicate-test-name"),
                ["features/counter.feature:3: error[duplicate-test-name]: the scenario \"totals :: a total is shown\" has the test name \"Counter :: totals :: a total is shown\", which the scenario \"a total is shown\" at features/totals.feature:3 also has. A test name points at one scenario; rename one of them, avoiding \" :: \" inside a feature name or title.".to_string()],
                "{}",
                ctx.world.run().output
            );
        },
    );
    reg.define(r"^no scenario from either file runs$", |ctx, _, _| {
        let r = ctx.world.run();
        assert!(r.ran.is_empty(), "step code ran for {:?}", r.ran);
        assert!(
            !r.trial_names().iter().any(|n| n.starts_with("Counter")),
            "a scenario trial ran:\n{}",
            r.output
        );
    });
    reg.define(
        r#"^the run names both "counter\.feature" and "tally\.feature"$"#,
        |ctx, _, _| {
            assert_eq!(
                ctx.world.run().refusals("duplicate-feature-name"),
                ["features/counter.feature:1: error[duplicate-feature-name]: the feature name \"Counter\" is also declared by features/tally.feature:1. Give each feature file in a folder a name of its own.".to_string()],
                "{}",
                ctx.world.run().output
            );
        },
    );
}

/// What the build measured and decided about names, run before the libtest
/// run (skipped under a selection or `--list`, like `prove_d71_rows`): the
/// selections a refused folder meets, the manifest, and the namespace the
/// runner's own check trials share with scenario names. Exits 1 on a failed
/// proof.
fn prove_name_cases() {
    let args = libtest_mimic::Arguments::from_args();
    if args.list || args.exact || args.filter.is_some() || !args.skip.is_empty() {
        return;
    }
    let mut failures: Vec<String> = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            failures.push(what);
        }
    };

    // Every selection: the refusal is on record, so each is red (D21, D152),
    // and the framed text is shown under each: by the check trial when it is
    // selected, at the end of the run when a selection hides it (D96 names
    // both files; D119 names a place).
    for (label, extra, by_the_trial) in [
        ("no selection", vec![], true),
        ("a filter naming the refusal's trial", vec!["refused"], true),
        ("a filter naming a scenario", vec!["Counter"], false),
        (
            "--exact on a scenario's name",
            vec!["--exact", "Counter :: a total is shown"],
            false,
        ),
        (
            "--skip of the refusal's trial",
            vec!["--skip", "refused"],
            false,
        ),
        ("--list", vec!["--list"], false),
        ("--ignored", vec!["--ignored"], false),
        (
            "--list with a filter naming a scenario",
            vec!["--list", "Counter"],
            false,
        ),
    ] {
        let r = names_run(&SAME_FEATURE_NAME, &extra, None);
        check(
            r.code == Some(101),
            format!("{label}: exit code {:?}, not 101:\n{}", r.code, r.output),
        );
        check(
            r.ran.is_empty(),
            format!("{label}: a scenario ran: {:?}", r.ran),
        );
        check(
            r.refusals("duplicate-feature-name").len() == 1,
            format!("{label}: the framed text is not shown once:\n{}", r.output),
        );
        // Where it is shown: by the trial (libtest's failure text, no prefix, on
        // the standard output), or at the end of the run, on the standard
        // error, with the runner's prefix (A1); never on both, never on a
        // listing's standard output.
        let on_out = NamesRun::lines_of(&r.stdout, "duplicate-feature-name");
        let on_err = NamesRun::lines_of(&r.stderr, "duplicate-feature-name");
        if by_the_trial {
            check(
                on_out.len() == 1
                    && on_err.is_empty()
                    && !on_out[0].starts_with("gherkin-cargo-test: "),
                format!(
                    "{label}: not shown once, unprefixed, by the trial:\n{}",
                    r.output
                ),
            );
        } else {
            check(
                on_out.is_empty()
                    && on_err.len() == 1
                    && on_err[0].starts_with("gherkin-cargo-test: "),
                format!(
                    "{label}: not shown once on stderr with the prefix:\n{}",
                    r.output
                ),
            );
        }
        // The refusal is the cause: no note about an empty selection beside it.
        check(
            !r.output.contains("lists nothing"),
            format!(
                "{label}: a note about the selection beside the refusal:\n{}",
                r.output
            ),
        );
    }

    // The manifest: an older one stays; the control run replaces it.
    let older = "OLDER MANIFEST\n";
    let refused = names_run(&SAME_TEST_NAME, &[], Some(older));
    check(
        refused.manifest.as_deref() == Some(older),
        format!(
            "a refused folder left the manifest as {:?}",
            refused.manifest
        ),
    );
    // The D21 row of manifest-integrity.feature: two feature files that
    // declare one feature name (second read, claim 8.3).
    let refused_feature = names_run(&SAME_FEATURE_NAME, &[], Some(older));
    check(
        refused_feature.manifest.as_deref() == Some(older),
        format!(
            "a folder with one feature name twice left the manifest as {:?}",
            refused_feature.manifest
        ),
    );
    let fine = names_run(
        &[
            ("counter.feature", "Counter", "a total is shown"),
            ("ledger.feature", "Ledger", "a total is shown"),
        ],
        &[],
        Some(older),
    );
    check(
        fine.code == Some(0) && fine.manifest.as_deref().is_some_and(|m| m != older),
        format!(
            "the control run did not replace the manifest ({:?}):\n{}",
            fine.code, fine.output
        ),
    );

    // Measured (item 3): trial names collide today in each case, and
    // libtest-mimic accepts two trials of one name. With the check these
    // folders are refused, so the trial names are taken from the same
    // construction the runner uses (`<Feature> :: <title>`), and the cases
    // are shown to be the ones the check refuses.
    for (label, files, name) in [
        (
            "two files, one feature name, one title",
            [("a.feature", "Counter", "t"), ("b.feature", "Counter", "t")],
            "duplicate-feature-name",
        ),
        (
            "\" :: \" in a feature name and a title",
            SAME_TEST_NAME,
            "duplicate-test-name",
        ),
    ] {
        let r = names_run(&files, &[], None);
        check(
            r.refusals(name).len() == 1,
            format!("{label}: not refused under {name}:\n{}", r.output),
        );
    }

    // A name made equal by a label (the owner, 2026-12-29): the parked
    // scenario is listed as "[skip] Pay :: refund", the name of the other
    // feature's scenario. Refused with both places; cargo-nextest, which
    // lists and then runs one exact name in a process, gets the refusal too.
    let labelled: [NameFile; 2] = [
        ("counter.feature", "[skip] Pay", "refund"),
        ("totals.feature", "Pay", "@skip refund"),
    ];
    for args in [&[][..], &["--list"], &["--exact", "[skip] Pay :: refund"]] {
        let r = names_run(&labelled, args, None);
        check(
            r.code == Some(101)
                && r.ran.is_empty()
                && r.output.matches("features/counter.feature:3: error[duplicate-test-name]: the scenario \"refund\" has the test name \"[skip] Pay :: refund\", which the scenario \"refund\" at features/totals.feature:4 also has. A test name points at one scenario; rename one of them, avoiding \" :: \" inside a feature name or title.").count() == 1,
            format!("a name made equal by a label, {args:?}: {:?}\n{}", r.code, r.output),
        );
    }

    // Item 4: only scenarios count. A scenario named like a check trial of
    // its own file shares the trial's name and nothing refuses it (a
    // question for the owner): the file `tally.feature` holds the scenario
    // "step definitions are complete and unambiguous" under the feature
    // "tally", which is the name of the file's binding-check trial.
    let like_check = names_run(
        &[(
            "tally.feature",
            "tally",
            "step definitions are complete and unambiguous",
        )],
        &[],
        None,
    );
    let same = like_check
        .trial_names()
        .iter()
        .filter(|n| n.as_str() == "tally :: step definitions are complete and unambiguous")
        .count();
    check(
        like_check.code == Some(0)
            && same == 2
            && like_check.refusals("duplicate-test-name").is_empty(),
        format!(
            "a scenario named like a check trial: {same} trials of that name, exit {:?}:\n{}",
            like_check.code, like_check.output
        ),
    );

    if !failures.is_empty() {
        eprintln!(
            "features-0.13: the name cases failed:\n{}",
            failures.join("\n")
        );
        exit(1);
    }
    eprintln!(
        "features-0.13: the name cases pass (selections, manifest, the check-trial namespace)"
    );
}

// --- whole-sentence-patterns.feature and the D71 rows ---------------------------

#[derive(Default)]
struct Ws {
    defs: Vec<Def>,
    sentences: Vec<String>,
    /// For a refused pattern: sentences its accepted form must bind, and
    /// sentences it must not, and the form the scenario implies.
    probes: Vec<String>,
    wrong: Vec<String>,
    form: String,
    run: Option<SubRun>,
    /// Unit D's rows of the @D71 outline: the folder, the refusal's name, and
    /// what the run showed.
    names: Option<(Vec<NameFile>, &'static str)>,
    names_run: Option<NamesRun>,
}

impl Ws {
    fn run(&self) -> &SubRun {
        self.run.as_ref().expect("the suite has run")
    }

    fn pattern(&self) -> &str {
        match self.defs.first() {
            Some(Def::Pattern(p)) => p,
            other => panic!("the Given defined one pattern, not {other:?}"),
        }
    }

    fn refusal(&self) -> String {
        self.run()
            .refusal()
            .unwrap_or_else(|| panic!("the definition must be refused:\n{}", self.run().all()))
    }

    /// The accepted form the refusal shows.
    fn shown_form(&self) -> String {
        let r = self.refusal();
        let start =
            r.find(" Write it as ").expect("the refusal shows a form") + " Write it as ".len();
        let end = r[start..]
            .find(". The pattern ")
            .map(|e| start + e)
            .expect("the form ends its sentence");
        r[start..end].to_string()
    }
}

fn ran_definition(w: &Ws, sentence: &str, definition: usize) {
    let run = w.run();
    if w.sentences
        .iter()
        .all(|s| run.ran.iter().any(|(r, _)| r == s))
    {
        assert_eq!(
            run.code,
            Some(0),
            "a sub-run whose every sentence has step code is green:\n{}",
            run.all()
        );
    }
    let ran: Vec<usize> = run
        .ran
        .iter()
        .filter(|(s, _)| s == sentence)
        .map(|(_, d)| *d)
        .collect();
    assert_eq!(
        ran,
        vec![definition],
        "\"{sentence}\" must run the code of definition {definition}:\n{}",
        run.all()
    );
}

fn counter_pattern(w: &mut Ws, rust: &str) {
    w.defs = vec![Def::Pattern(rust.to_string())];
    w.probes = vec!["the counter is 5".into()];
    w.wrong = vec!["the counter is 5 today".into()];
    w.form = r"^the counter is (\d+)$".into();
}

fn whole_sentence_steps(reg: &mut StepRegistry<Ws>) {
    // --- Givens: the Rust text of each is the definition ---------------------

    reg.define(
        r#"^a step author in either runner defines a pattern that starts with \^ and ends with \$, for "the counter is" followed by a number: `/[^`]+/` in the JavaScript runner, `([^`]+)` in the Rust runner$"#,
        |ctx, a, _| ctx.world.defs = vec![Def::Pattern(a[0].clone())],
    );
    reg.define(
        r#"^a step author in either runner defines a pattern for "I add" or "I subtract" followed by a number, with the bar between the two words inside a group: `/[^`]+/` in the JavaScript runner, `([^`]+)` in the Rust runner$"#,
        |ctx, a, _| ctx.world.defs = vec![Def::Pattern(a[0].clone())],
    );
    reg.define(
        r#"^a step author in either runner defines the exact string "([^"]+)"$"#,
        |ctx, a, _| ctx.world.defs = vec![Def::Exact(a[0].clone())],
    );
    reg.define(
        r#"^a feature holds the sentences "([^"]+)" and "([^"]+)"$"#,
        |ctx, a, _| ctx.world.sentences = a.to_vec(),
    );
    reg.define(
        r#"^a feature holds the sentence "([^"]+)"$"#,
        |ctx, a, _| ctx.world.sentences = a.to_vec(),
    );
    reg.define(
        r#"^a step author defines a pattern for "the counter is" followed by a number, written with .+: `/[^`]+/[a-z]*` in the JavaScript runner, `([^`]+)` in the Rust runner$"#,
        |ctx, a, _| counter_pattern(&mut ctx.world, &a[0]),
    );
    reg.define(
        r#"^a step author defines a pattern meant for "I add" or "I subtract" followed by a number, with the alternation bar outside every group: `/[^`]+/` in the JavaScript runner, `([^`]+)` in the Rust runner$"#,
        |ctx, a, _| {
            let w = &mut ctx.world;
            w.defs = vec![Def::Pattern(a[0].clone())];
            w.probes = vec!["I add 5".into(), "I subtract 2".into()];
            w.wrong = vec!["I add 5 and I subtract 2".into(), "I subtract".into()];
            w.form = r"^(?:I add (\d+)|I subtract (\d+))$".into();
        },
    );
    reg.define(
        r"^a step author in the Rust runner defines a pattern whose marker for ignoring case comes before the \^, `([^`]+)`$",
        |ctx, a, _| counter_pattern(&mut ctx.world, &a[0]),
    );
    // The Rust runner writes the JavaScript literal's source as a plain
    // string (the feature's preamble): the text between the slashes.
    reg.define(
        r#"^a step author defines two whole-sentence patterns, one for "the pairing fails" and one for "the pairing fails with the reason" followed by a reason, written as the JavaScript runner writes them: `/([^`]+)/` and `/([^`]+)/`$"#,
        |ctx, a, _| {
            ctx.world.defs = vec![Def::Pattern(a[0].clone()), Def::Pattern(a[1].clone())];
        },
    );
    reg.define(
        r#"^a step author in the Rust runner defines a pattern for "the counter is" followed by a number, with the marker for ignoring case after the \^, `([^`]+)`$"#,
        |ctx, a, _| ctx.world.defs = vec![Def::Pattern(a[0].clone())],
    );

    // --- When ------------------------------------------------------------------

    reg.define(r"^the suite runs(?: in either runner)?$", |ctx, _, _| {
        let w = &mut ctx.world;
        if w.sentences.is_empty() {
            w.sentences = vec!["the counter is 5".into()];
        }
        w.run = Some(sub_run(&w.defs, &w.sentences));
    });

    // --- Then: a sentence runs, or has no step code ----------------------------

    reg.define(
        r#"^the run shows "([^"]+)" running the code of that definition$"#,
        |ctx, a, _| ran_definition(&ctx.world, &a[0], 1),
    );
    reg.define(
        r#"^the run shows "([^"]+)" and "([^"]+)" each running the code of that definition$"#,
        |ctx, a, _| {
            ran_definition(&ctx.world, &a[0], 1);
            ran_definition(&ctx.world, &a[1], 1);
        },
    );
    reg.define(
        r#"^the run shows "([^"]+)" running the code of the (first|second) definition$"#,
        |ctx, a, _| ran_definition(&ctx.world, &a[0], if a[1] == "first" { 1 } else { 2 }),
    );
    reg.define(
        r#"^the run names "([^"]+)" as a sentence with no step code$"#,
        |ctx, a, _| {
            let run = ctx.world.run();
            assert!(
                !run.ran.iter().any(|(s, _)| s == &a[0]),
                "\"{}\" must run no step code",
                a[0]
            );
            assert!(
                run.stdout
                    .contains("unbound steps would register as ignored")
                    && run.stdout.contains(&format!("// {}\n", a[0])),
                "the run must name \"{}\" as unbound:\n{}",
                a[0],
                run.all()
            );
        },
    );
    reg.define(
        r"^the run reports no collision between the two definitions$",
        |ctx, _, _| {
            let run = ctx.world.run();
            assert_eq!(
                run.code,
                Some(0),
                "every trial of the sub-run passes:\n{}",
                run.all()
            );
            assert!(
                !run.all().contains("matching >1 definition"),
                "{}",
                run.all()
            );
            assert!(!run.all().contains("Ambiguous step"), "{}", run.all());
            assert!(run.refusal().is_none(), "{}", run.all());
        },
    );

    // --- Then: a refusal ---------------------------------------------------------

    reg.define(
        r"^the step author sees a refusal that names the pattern$",
        |ctx, _, _| {
            let w = &ctx.world;
            let r = w.refusal();
            assert!(
                r.contains(&format!(
                    ": error[whole-sentence]: the pattern {} is not ",
                    w.pattern()
                )),
                "{r}"
            );
        },
    );
    reg.define(
        r"^the refusal names the file and the line where the pattern is defined$",
        |ctx, _, _| {
            let r = ctx.world.refusal();
            let place = format!("tests/features-0.13.rs:{}: error[", marker("define"));
            assert!(r.starts_with(&place), "{place} expected:\n{r}");
        },
    );
    reg.define(
        r"^the refusal says the pattern is not written in the whole-sentence form because it has (.+)$",
        |ctx, a, _| {
            let said = match a[0].as_str() {
                "no `^` at the start" => "it does not start with ^",
                "no `$` at the end" => "it does not end with $",
                "the multi-line flag" => "it has the multi-line flag",
                "a bar outside every group" => "it has a bar outside every group",
                other => panic!("a fault this step does not know: {other}"),
            };
            let r = ctx.world.refusal();
            assert!(r.contains(&format!("is not written in the whole-sentence form: {said}.")), "{r}");
        },
    );
    reg.define(r"^the refusal shows the accepted form$", |ctx, _, _| {
        // The form the scenario implies, exactly; defined as shown, it is
        // accepted, binds the sentences meant, and no longer one.
        let w = &ctx.world;
        let form = w.shown_form();
        assert_eq!(form, w.form);
        let mut fresh: StepRegistry<()> = StepRegistry::new();
        fresh.define(&form, |_, _, _| {});
        for s in &w.probes {
            assert!(
                fresh.find(s).is_some(),
                "the accepted form {form} must bind \"{s}\""
            );
        }
        for s in &w.wrong {
            assert!(
                fresh.find(s).is_none(),
                "the accepted form {form} must not bind \"{s}\""
            );
        }
    });
    reg.define(
        r"^the refusal says the pattern may still be a correct one, and that it is refused because the check reads how a pattern is written, never what it means$",
        |ctx, _, _| {
            let r = ctx.world.refusal();
            assert!(r.ends_with(&format!(" {TAIL}")), "{r}");
        },
    );
    reg.define(r"^no sentence is bound to that pattern$", |ctx, _, _| {
        let w = &ctx.world;
        let run = w.run();
        // The run stopped at the definition: no scenario ran, nothing ran
        // the pattern's code, and the target failed.
        assert_eq!(run.code, Some(101), "{}", run.all());
        assert!(run.ran.is_empty(), "no step code ran: {:?}", run.ran);
        assert!(
            !run.stdout.contains("running "),
            "no trial started:\n{}",
            run.all()
        );
        // And a registry whose author caught the refusal holds nothing for it.
        let mut sentences = w.probes.clone();
        sentences.extend(w.wrong.iter().cloned());
        for (s, bound) in probe_bound(w.pattern(), &sentences) {
            assert!(!bound, "\"{s}\" is bound to nothing");
        }
    });
    reg.define(
        r"^the step author sees the refusal given to any pattern that does not start with \^$",
        |ctx, _, _| {
            let w = &ctx.world;
            let r = w.refusal();
            assert!(
                r.contains(&format!(
                    ": error[whole-sentence]: the pattern {} is not written in the whole-sentence form: it does not start with ^. Write it as "
                , w.pattern())),
                "{r}"
            );
            assert!(r.ends_with(&format!(" {TAIL}")), "{r}");
        },
    );
    reg.define(
        r"^the accepted form the refusal shows has the marker after the \^, `([^`]+)`$",
        |ctx, a, _| {
            let w = &ctx.world;
            assert_eq!(w.shown_form(), a[0]);
            let mut fresh: StepRegistry<()> = StepRegistry::new();
            fresh.define(&a[0], |_, _, _| {});
            assert!(fresh.find("The Counter is 5").is_some());
        },
    );
}

/// how-a-refusal-arrives.feature, the @D71 outline: every step of the four
/// rows of units A and D. The outline stays held by its one title, for its rows
/// of the JavaScript runner, so `prove_d71_rows` below runs these.
fn refusal_name_steps(reg: &mut StepRegistry<Ws>) {
    reg.define(
        r"^a suite for (?:either runner|the Rust runner) that holds (a pattern not written in the whole-sentence form|a pattern whose marker for ignoring case comes before the \^)$",
        |ctx, a, _| {
            let rust = if a[0].starts_with("a pattern not") {
                r"the counter is (\d+)$"
            } else {
                r"(?i)^the counter is (\d+)$"
            };
            counter_pattern(&mut ctx.world, rust);
        },
    );
    reg.define(
        r"^a suite for either runner that holds (two feature files in one folder that declare the same feature name|two scenarios that would share one test name)$",
        |ctx, a, _| {
            ctx.world.names = Some(if a[0].starts_with("two feature files") {
                (SAME_FEATURE_NAME.to_vec(), "duplicate-feature-name")
            } else {
                (SAME_TEST_NAME.to_vec(), "duplicate-test-name")
            });
        },
    );
    reg.define(r"^the suite runs$", |ctx, _, _| {
        let w = &mut ctx.world;
        if let Some((files, _)) = &w.names {
            w.names_run = Some(names_run(files, &[], None));
            return;
        }
        w.sentences = vec!["the counter is 5".into()];
        w.run = Some(sub_run(&w.defs, &w.sentences));
    });
    reg.define(
        r"^the step author sees the refusal's short fixed name in its message$",
        |ctx, _, _| {
            if let (Some((_, name)), Some(run)) = (&ctx.world.names, &ctx.world.names_run) {
                let lines = run.refusals(name);
                assert_eq!(lines.len(), 1, "one refusal line:\n{}", run.output);
                assert!(
                    lines[0].contains(&format!(": error[{name}]: ")),
                    "{}",
                    lines[0]
                );
                return;
            }
            let r = ctx.world.refusal();
            assert!(r.contains(": error[whole-sentence]: "), "{r}");
        },
    );
    // The line the run printed is looked up in the release notes as they are
    // in the repository (`notes`).
    reg.define_exact(notes::STEP, |ctx, _, _| {
        if let (Some((_, name)), Some(run)) = (&ctx.world.names, &ctx.world.names_run) {
            notes::upgrade_section_names(&run.refusals(name)[0]);
            return;
        }
        notes::upgrade_section_names(&ctx.world.refusal());
    });
}

/// A row of the `@D71` outline whose refusal another proof of this target
/// already shows whole (units B and EF): the name, the run that raises it, and
/// the line it printed.
#[derive(Default)]
struct OtherRow {
    name: &'static str,
    run: Option<fn() -> String>,
    line: Option<String>,
}

/// A folder with one feature file whose scenario title holds `character`.
fn run_with_character(character: char) -> String {
    let title: &'static str = Box::leak(format!("a total{character}is shown").into_boxed_str());
    names_run(&[("counter.feature", "The counter", title)], &[], None).output
}

fn all_of(ran: project::Ran) -> String {
    format!("{}{}", ran.stdout, ran.stderr)
}

fn other_d71_steps(reg: &mut StepRegistry<OtherRow>) {
    reg.define(
        r"^a suite for either runner that holds (.+)$",
        |ctx, a, _| {
            let (name, run): (&'static str, fn() -> String) = match a[0].as_str() {
                "a feature file holding an invisible character" => {
                    ("invisible-character", || run_with_character('\u{a0}'))
                }
                "a feature file holding a character that begins a terminal control code" => {
                    ("invisible-character", || run_with_character('\u{1b}'))
                }
                "a feature file holding a character that reverses the order of its text" => {
                    ("invisible-character", || run_with_character('\u{202e}'))
                }
                "a step that ends the process with a success code while a scenario runs" => {
                    ("early-exit", || {
                        let p = project::Project::new(&[("saved", "exit 0")]);
                        all_of(p.run("plain", &project::IN_ORDER))
                    })
                }
                "a full run that ends with no manifest in place where one was asked for" => {
                    ("unplaced-manifest", || {
                        // Only the placing is left: the exit comes at the
                        // outcome of the last scenario, the last trial.
                        let p =
                            project::Project::new(&[("shown", "nothing"), ("saved", "stall 0")]);
                        all_of(project::until_the_exit_came_after(&p, "saved", || {
                            p.command("manifest", &project::IN_ORDER)
                        }))
                    })
                }
                "a file under a pending file's name that does not carry the runner's mark" => {
                    ("foreign-pending-file", || {
                        let p = project::Project::new(&[("saved", "nothing")]);
                        p.write(project::PENDING, "my own notes");
                        all_of(p.run("manifest", &[]))
                    })
                }
                other => panic!("which suite is {other}?"),
            };
            ctx.world.name = name;
            ctx.world.run = Some(run);
        },
    );
    reg.define(r"^the suite runs$", |ctx, _, _| {
        let run = ctx.world.run.expect("a suite");
        let output = run();
        let tag = format!("error[{}]: ", ctx.world.name);
        let lines: Vec<&str> = output.lines().filter(|l| l.contains(&tag)).collect();
        assert_eq!(lines.len(), 1, "one refusal line:\n{output}");
        ctx.world.line = Some(lines[0].to_string());
    });
    reg.define(
        r"^the step author sees the refusal's short fixed name in its message$",
        |ctx, _, _| assert!(ctx.world.line.is_some(), "the run printed the name"),
    );
    reg.define_exact(notes::STEP, |ctx, _, _| {
        notes::upgrade_section_names(ctx.world.line.as_ref().expect("the line"));
    });
}

/// Every row of the `@D71` outline that the Rust runner owns, run whole with
/// step code: the four of units A and D, the six whose refusal other proofs
/// of this target show (units B and EF), then the seven about a need
/// (`host::prove_d71_rows`). The outline itself stays held by its one title,
/// for its rows of the JavaScript runner. Skipped under a selection or
/// `--list`, where it would print into a listing.
fn prove_d71_rows() {
    let args = libtest_mimic::Arguments::from_args();
    if args.list || args.exact || args.filter.is_some() || !args.skip.is_empty() {
        return;
    }
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scope/0.13/features/how-a-refusal-arrives.feature");
    let text = fs::read_to_string(&file).expect("read how-a-refusal-arrives.feature");
    let parsed = parse_feature(&text, &file.display().to_string()).expect("parses");
    let row = |title: &str| {
        let name = format!("A refusal added in 0.13.0 carries its short fixed name: {title}");
        parsed
            .scenarios
            .iter()
            .find(|s| s.name.starts_with(&name))
            .unwrap_or_else(|| panic!("no row {title:?}"))
    };
    let failed = |title: &str, e: String| -> ! {
        eprintln!("features-0.13: the D71 row {title:?} failed:\n{e}");
        exit(1)
    };
    let mut reg = StepRegistry::new();
    refusal_name_steps(&mut reg);
    let mut proved = 0;
    for title in [
        "two feature files in one folder that declare the same feature name",
        "two scenarios that would share one test name",
        "a pattern not written in the whole-sentence form",
        "a pattern whose marker for ignoring case comes before the ^",
    ] {
        let sc = row(title);
        assert_eq!(sc.steps.last().expect("steps").text, notes::STEP);
        if let Err(e) = execute_steps(&sc.steps, &reg, Ws::default()) {
            failed(title, e);
        }
        proved += 1;
    }
    let mut other = StepRegistry::new();
    other_d71_steps(&mut other);
    for title in [
        "a feature file holding an invisible character",
        "a feature file holding a character that begins a terminal control code",
        "a feature file holding a character that reverses the order of its text",
        "a step that ends the process with a success code while a scenario runs",
        "a full run that ends with no manifest in place where one was asked for",
        "a file under a pending file's name that does not carry the runner's mark",
    ] {
        let sc = row(title);
        assert_eq!(sc.steps.last().expect("steps").text, notes::STEP);
        if let Err(e) = execute_steps(&sc.steps, &other, OtherRow::default()) {
            failed(title, e);
        }
        proved += 1;
    }
    proved += host::prove_d71_rows();
    assert_eq!(
        proved, 17,
        "every row of the outline that the Rust runner owns"
    );
    eprintln!("features-0.13: {proved} D71 rows pass every step, the release notes among them");
    prove_the_other_messages();
}

/// The Rust rows of the outlines of D21 (two), D134 and D175 that are bound
/// here, each run alone as this binary's own trial. The register holds each
/// outline by its title, for the sibling's rows, so it would excuse these rows
/// too: a row whose step lost its definition would leave one more ignored
/// placeholder and a green target. A child run rather than a check that each
/// step matches a definition: it also shows that the row passed. Skipped as
/// `prove_d71_rows` is.
fn prove_the_rust_rows() {
    let args = libtest_mimic::Arguments::from_args();
    if args.list || args.exact || args.filter.is_some() || !args.skip.is_empty() {
        return;
    }
    for (outline, row) in [
        ("D21", "The manifest's integrity :: An older manifest survives a run in which something ends the process with a success code while \"the counter is saved\" is running [12]"),
        ("D21", "The manifest's integrity :: An older manifest survives a run in which the process is killed while \"the counter is saved\" is running [15]"),
        ("D134", "The manifest's integrity :: A full run that ends with no manifest of its own in place is red when the project asked for one: the Rust runner [2]"),
        ("D175", "Runs that end early :: A success exit after one scenario has passed and before the others have run is red: in the Rust runner [3]"),
    ] {
        let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
        clean(&mut cmd);
        let out = cmd.args(["--exact", row]).output().expect("run the row");
        let stdout = String::from_utf8_lossy(&out.stdout);
        if !stdout.contains("test result: ok. 1 passed;") {
            eprintln!(
                "features-0.13: the Rust row of the {outline} outline did not run and pass: {row}\n{stdout}{}",
                String::from_utf8_lossy(&out.stderr)
            );
            exit(1)
        }
    }
}

/// The rows of the release notes' table whose names the `@D71` outline does
/// not hold. Each of their messages is held against the line a run prints; at
/// the end no row of the table is left that was not.
fn prove_the_other_messages() {
    let project = || project::Project::new(&[("saved", "nothing")]);
    let needs = |name: &str| {
        let scenarios = [("the total is shown", "", "the total is shown")];
        suite::Suite::new()
            .feature("jobs", "Jobs", "", &scenarios)
            .need(name, suite::SANDBOX, "yes")
            .run(&[])
    };
    let mut runs: Vec<(&str, String)> = vec![
        ("not-utf8", {
            let p = project();
            fs::write(p.dir.join("features/ledger.feature"), b"Feature: C\xff\n").expect("write");
            all_of(p.run("plain", &[]))
        }),
        ("unused-need", all_of(needs("sandbox"))),
        ("invalid-need-name", all_of(needs("Sandbox"))),
        (
            "copy-stopped",
            all_of(project::Project::new(&[("saved", "exit 7")]).run("plain", &[])),
        ),
        ("copy-start-failed", {
            // Eight runs are nested already: README, "Known limits".
            let p = project();
            let mut cmd = p.command("plain", &[]);
            cmd.env("GCT_SUPERVISED_RUN", "8:no-such-file");
            let ran = project::Ran::of(cmd.output().expect("run"));
            assert!(
                ran.stderr.contains("8 supervised runs are nested already"),
                "{}",
                ran.stderr
            );
            all_of(ran)
        }),
        ("second-run", {
            // A step that calls `run()`. The file of the call stands in the
            // project, so that the message has no sentence about its place.
            let p = project::Project::new(&[("saved", "again")]);
            fs::create_dir_all(p.dir.join("tests/supervised")).expect("make the folder");
            p.write("tests/supervised/project.rs", "");
            all_of(p.run("plain", &[]))
        }),
        ("manifest-placing-failed", {
            let p = project();
            fs::create_dir(p.dir.join(project::MANIFEST)).expect("a folder in the way");
            all_of(p.run("manifest", &[]))
        }),
        ("unmet-scenario", {
            let tagged = [("the total is shown", "@needs:sandbox", "the total is shown")];
            let suite = suite::Suite::new()
                .feature("jobs", "Jobs", "", &tagged)
                .need("sandbox", suite::SANDBOX, "no");
            all_of(suite.run(&["--include-ignored"]))
        }),
    ];
    runs.extend(supervisor_lines());
    for (name, output) in &runs {
        let tag = format!("error[{name}]: ");
        let lines: Vec<&str> = output.lines().filter(|l| l.contains(&tag)).collect();
        assert_eq!(lines.len(), 1, "one line of {name}:\n{output}");
        notes::upgrade_section_names(lines[0]);
    }
    // The two lines that only Linux can stage here (`supervisor_lines`).
    let unstaged: &[&str] = if cfg!(target_os = "linux") {
        &[]
    } else {
        &["copy-end-unknown", "copy-report-failed"]
    };
    assert_eq!(
        notes::rows_not_fitted(),
        unstaged,
        "rows of the release notes' table whose message no run was held against"
    );
    eprintln!("features-0.13: every message of the release notes' table fits a line a run printed");
}

/// A run for `copy-end-unknown` (SIGCHLD ignored) and one for
/// `copy-report-failed` (a limit on a file's size, for a full disk).
#[cfg(target_os = "linux")]
fn supervisor_lines() -> Vec<(&'static str, String)> {
    let p = project::Project::new(&[("saved", "nothing")]);
    let under = |args: &[String]| {
        let mut cmd = p.command_of(Path::new("env"), "plain", &[]);
        cmd.args(args)
            .arg(std::env::current_exe().expect("this binary"));
        project::Ran::of(cmd.output().expect("run env"))
    };
    let unknown = all_of(under(&["--ignore-signal=CHLD".to_string()]));
    let limited = |limit: usize| {
        under(&[
            "--ignore-signal=XFSZ".to_string(),
            "prlimit".to_string(),
            format!("--fsize={limit}"),
        ])
    };
    // The smallest limit under which the run is green; one byte less cuts
    // the copy's last report alone.
    let (mut red, mut green) = (0, 8192);
    assert_eq!(limited(green).code, Some(0), "a green run under the limit");
    while green - red > 1 {
        let limit = (red + green) / 2;
        match limited(limit).code {
            Some(0) => green = limit,
            _ => red = limit,
        }
    }
    vec![
        ("copy-end-unknown", unknown),
        ("copy-report-failed", all_of(limited(red))),
    ]
}

#[cfg(not(target_os = "linux"))]
fn supervisor_lines() -> Vec<(&'static str, String)> {
    Vec::new()
}

fn main() {
    child_mode();
    characters::child_mode();
    project::child_mode();
    suite::child_mode();
    evidence::on_panic();
    prove_d71_rows();
    prove_the_rust_rows();
    prove_name_cases();
    Features::new("scope/0.13/features")
        .feature("whole-sentence-patterns", whole_sentence_steps)
        .feature("how-a-refusal-arrives", refusal_name_steps)
        .feature("invisible-characters", characters::invisible_steps)
        .feature("more-refused-characters", characters::more_steps)
        .feature("feature-names", feature_names_steps)
        .feature("runs-that-end-early", early::early_steps)
        .feature("manifest-integrity", early::manifest_steps)
        .feature("host-needs", host::needs_steps)
        .feature("host-skips-in-the-verdict", host::skips_steps)
        .feature("rulings-of-2026-12-03", host::rulings_steps)
        // --- The JavaScript runner (another build), D114 -------------------
        // Every row of these files is NOT-APPLICABLE in the map.
        // failures-outside-a-step: rows 12 and 21 are marked (?) in the map
        // (failures.md, question 1); held here on its narrowest reading.
        .wip("failures-outside-a-step")
        // frozen-definitions: rows 28 and 36 are marked (?) (definitions.md,
        // question 3).
        .wip("frozen-definitions")
        .wip("pending-timers-that-count")
        .wip("step-code-the-runner-reads")
        .wip("step-lint-rest-form")
        .wip_scenarios(
            "host-needs",
            [
                "On vitest a declared need is judged used for the directory as a whole",
                "On vitest a used need is judged declared for the directory as a whole",
            ],
        )
        // Rows 29, 38 and 48 are marked (?) in the map (host.md).
        .wip_scenarios(
            "host-skips-in-the-verdict",
            [
                "A scenario the test file itself skips, with no need tag, turns the run red",
                "A run made red by a scenario the test file itself skips writes no manifest and leaves the older one as it is",
                "The runner's own checks of a test file that skips a scenario itself still run",
                "On vitest a host said to have everything is judged for the directory as a whole",
            ],
        )
        .wip_scenarios(
            "how-a-refusal-arrives",
            [
                "A refused definition makes the run red on <runtime>",
                "A refused definition in a file that registered no test first makes the run red on <runtime>",
            ],
        )
        .wip_scenarios(
            "manifest-integrity",
            [
                "Before the check has run, the manifest of a Bun run is not in its real place",
                "On Bun the check moves the manifest into place when everything agrees",
                "On Bun the check moves a manifest that records a failure into place when Bun agrees with it",
                "On Bun the check puts no manifest in place when the manifest disagrees with <source>",
                "On Bun the check's own report file is kept outside the project's folders while the check runs",
                "On Bun the check removes its own report file once it has read it",
                "On Bun the check reads the report file the project's own configuration names, where it is",
                "On Bun the check leaves the report file the project's own configuration names",
                "On Bun the check refuses when it cannot show that what it reads belongs to the run it started: <case>",
                "On Bun a full run started without the check is red when the project asked for a manifest",
                "On Bun a project that asked for no manifest runs without the check as before",
                "On Bun a disagreement in a run of several <parts> puts no manifest of that run in place",
            ],
        )
        .wip_scenarios(
            "rulings-of-2026-12-03",
            [
                "A run of one test file is not judged for a scenario the test file itself skips",
                "A test file that skips every scenario and the runner's own checks is red on <runtime>",
                "A scenario the test file itself skips turns the run red when no manifest was asked for",
                "On vitest a failure that lands after the last test file ended withholds the manifest",
                "On Bun a bound runner's full run places its manifest only through the check",
            ],
        )
        // Row 65 is marked (?) in the map (failures.md).
        .wip_scenarios(
            "runs-that-end-early",
            [
                "In the JavaScript runner a success exit during a scenario is red and names that scenario",
                "A clean run that the user's own end hook ends with success stays green",
                "On Bun through the check a clean run that the user's own end hook ends with success is red, even where no manifest was asked for",
            ],
        )
        .wip_scenarios(
            "whole-sentence-patterns",
            [
                "A pattern carrying <flag> is refused when it is defined",
                "In the JavaScript runner a whole-sentence pattern that ignores case binds a sentence differing only in capitals",
            ],
        )
        // --- Held, each for the reason beside it ------------------------------
        // Not built here: D114 gives the name-filter messages to the
        // JavaScript runner.
        .wip("name-filters")
        // The @D71 outline: rows of both runners, held by its one title (the
        // register cannot hold a single row). `prove_d71_rows` runs every row
        // of the Rust runner whole.
        .wip_scenarios(
            "how-a-refusal-arrives",
            ["A refusal added in 0.13.0 carries its short fixed name: <refusal>"],
        )
        // Outlines whose rows belong to both runners, held by their one title
        // (the register cannot hold a single row). Bound and run: of the D21
        // outline the rows "something ends the process with a success code"
        // and "the process is killed" (unit EF; the rows of a refused pattern,
        // a refused character, one feature name twice and a need are proved by
        // tests/refusal-frame.rs, tests/invisible-characters.rs,
        // `prove_name_cases` and tests/host-needs.rs, and not bound), and of
        // the D134 outline the Rust runner's row. `prove_the_rust_rows` sees
        // that these three run. The JavaScript runner's rows are the
        // sibling's.
        .wip_scenarios(
            "manifest-integrity",
            [
                "An older manifest survives a run in which <what happens>",
                "A full run that ends with no manifest of its own in place is red when the project asked for one: <runner>",
            ],
        )
        // The same for D175: the Rust runner's row is bound and run
        // (`prove_the_rust_rows` sees that it does), the rows on Node and
        // on Bun are the sibling's.
        .wip_scenarios(
            "runs-that-end-early",
            ["A success exit after one scenario has passed and before the others have run is red: <where>"],
        )
        // Worded for Bun, whose temporary manifest waits for a check. Their
        // Rust form is of the design tier: src/placing/tests.rs and
        // tests/supervised-copy.rs ("a killed supervisor") (map question 27).
        .wip_scenarios(
            "manifest-integrity",
            [
                "The temporary manifest of one manifest has the same name on every run",
                "The temporary manifests of two manifests have different names",
                "A temporary manifest stays as a record after <what happened>, until the next run replaces it",
                "A later run replaces the temporary manifest an earlier run left",
            ],
        )
        .run()
}
