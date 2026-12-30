// What only the manifest of the crate decides, and nothing else in the
// repository shows a fault in:
//
//  - what the published crate holds of `scope/`: the feature files, which the
//    packaged test target `features-0-13` reads, and none of the papers beside
//    them (`exclude`);
//  - the feature of the two unsupervised functions: a project that does not
//    ask for it has neither, every target of this repository is built here,
//    and the unpacked crate is right with and without it.
//
// And one proof that needs a project compiled for it: the place of a call in a
// source file whose name holds a line feed.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const FEATURES: &str = "scope/0.13/features";

/// cargo, to be run in `dir` with its outputs in `target`.
fn cargo(dir: &Path, target: &Path) -> Command {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for (k, _) in std::env::vars_os() {
        // What the cargo that runs this test set for it. Not the folder that
        // holds the downloaded crates, which a host may keep elsewhere.
        let name = k.to_string_lossy();
        if (name.starts_with("CARGO_") && name != "CARGO_HOME")
            || name == "RUSTFLAGS"
            || name.starts_with("RUSTC")
        {
            cmd.env_remove(&k);
        }
    }
    cmd.current_dir(dir).env("CARGO_TARGET_DIR", target);
    cmd
}

/// The names cargo would pack.
fn listed(repo: &Path) -> Vec<String> {
    let out = cargo(repo, &repo.join("target/package-list"))
        .args(["package", "--list", "--allow-dirty", "--offline"])
        .output()
        .expect("run cargo");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "cargo package --list: {errors}");
    let text = String::from_utf8_lossy(&out.stdout).replace('\\', "/");
    text.lines().map(str::to_string).collect()
}

/// Every file under `dir`, by its path from `repo`.
fn walk(repo: &Path, dir: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(repo.join(dir)).expect("list a folder") {
        let entry = entry.expect("entry");
        let name = format!("{dir}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            walk(repo, &name, out);
        } else {
            out.push(name);
        }
    }
}

#[test]
fn of_the_scope_folder_the_crate_ships_the_feature_files_and_nothing_else() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut packed = Vec::new();
    // Only the unpacked crate has this file, and there cargo lists nothing:
    // what lies under `scope/` is what was packed.
    if repo.join("Cargo.toml.orig").exists() {
        walk(repo, "scope", &mut packed);
    } else {
        packed = listed(repo);
        packed.retain(|name| name.starts_with("scope/"));
    }
    let packed: BTreeSet<String> = packed.into_iter().collect();

    let mut features = Vec::new();
    walk(repo, FEATURES, &mut features);
    let features: BTreeSet<String> = features
        .into_iter()
        .filter(|name| name.ends_with(".feature"))
        .collect();
    assert!(features.len() >= 16, "the contract's files: {features:?}");
    assert_eq!(packed, features);
}

const SEAM: &str = "unsupervised-test-seam";

/// The test targets that call one of the two unsupervised functions.
const CALLERS: [&str; 8] = [
    "declared-limits",
    "features-0.13",
    "guards-proof",
    "host-needs",
    "invisible-characters",
    "platform-proofs",
    "refusal-frame",
    "supervised-copy",
];

/// The files of `tests/` that are a test target, by their name.
fn test_files(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir.join("tests"))
        .expect("the tests folder")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect()
}

/// The test targets of `tests/` that `cargo test --no-run` built.
fn built(dir: &Path, target: &Path, more: &[&str]) -> BTreeSet<String> {
    let out = cargo(dir, target)
        .args(["test", "--no-run", "--offline", "--color", "never"])
        // A user's own setting could silence the lines read below.
        .args(["--config", "term.quiet=false"])
        .args(more)
        .output()
        .expect("run cargo");
    let said = String::from_utf8_lossy(&out.stderr).replace('\\', "/");
    assert!(out.status.success(), "cargo test --no-run {more:?}: {said}");
    said.lines()
        .filter_map(|l| l.trim().strip_prefix("Executable tests/"))
        .filter_map(|l| l.split_once(".rs ").map(|(name, _)| name.to_string()))
        .collect()
}

/// A target that needs a feature is skipped by cargo without a word, so what
/// this repository's own `cargo test` builds is compared with what it holds.
#[test]
fn cargo_test_here_builds_every_target_with_no_flag() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    // The unpacked crate has no dependency on itself: the next test asks it.
    if repo.join("Cargo.toml.orig").exists() {
        return;
    }
    let target = repo.join("target/package-proof/repository");
    assert_eq!(built(repo, &target, &["--all-targets"]), test_files(repo));
}

#[test]
fn the_unpacked_crate_tests_without_the_feature_and_whole_with_it() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    if repo.join("Cargo.toml.orig").exists() {
        return;
    }
    let target = repo.join("target/package-proof/packaged");
    let out = cargo(repo, &target)
        .args(["package", "--allow-dirty", "--offline", "--color", "never"])
        .output()
        .expect("run cargo");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "cargo package: {said}");
    let unpacked = target.join(concat!(
        "package/gherkin-cargo-test-",
        env!("CARGO_PKG_VERSION")
    ));
    let inside = repo.join("target/package-proof/inside");
    let all = test_files(&unpacked);
    assert_eq!(all, test_files(repo));
    let mut without = all.clone();
    without.retain(|name| !CALLERS.contains(&name.as_str()));
    assert_eq!(without.len() + CALLERS.len(), all.len());
    assert_eq!(built(&unpacked, &inside, &[]), without);
    assert_eq!(built(&unpacked, &inside, &["--features", SEAM]), all);
}

/// A project's test target that calls both functions, one case for each run.
const CALLS: &str = r#"use gherkin_cargo_test::{Features, StepRegistry};
use libtest_mimic::Arguments;

fn steps(reg: &mut StepRegistry<()>) {
    reg.define_exact("it fails", |_, _, _| panic!("it fails"));
}

fn main() {
    let features = || Features::new("features").feature("a", steps);
    let args = Arguments::default();
    match std::env::var("CASE").expect("a case").as_str() {
        "run-with" => {
            features().__unsupervised_run_with(&args);
        }
        "trials" => drop(features().__unsupervised_build_trials()),
        "run-with-manifest" => {
            features().manifest("m").__unsupervised_run_with(&args);
        }
        "trials-manifest" => drop(features().manifest("m").__unsupervised_build_trials()),
        other => panic!("{other}"),
    }
}
"#;

const NAMES: &str = "use gherkin_cargo_test::RunReport;\n\nfn main() {}\n";

/// A project of its own, with the crate as its dependency.
fn project(dir: &Path, repo: &Path, asks: &str) {
    let manifest = format!(
        "[package]\nname = \"seam-user\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dev-dependencies]\nlibtest-mimic = \"0.8\"\ngherkin-cargo-test = {{ path = {:?}{asks} }}\n\n[[test]]\nname = \"calls\"\nharness = false\n\n[[test]]\nname = \"names\"\nharness = false\n",
        repo.display().to_string()
    );
    fs::write(dir.join("Cargo.toml"), manifest).expect("write the manifest");
}

#[test]
fn a_project_has_the_two_functions_only_when_it_asks_for_them() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("gct-seam-user-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for folder in ["src", "tests", "features"] {
        fs::create_dir_all(dir.join(folder)).expect("make the project");
    }
    fs::write(dir.join("src/lib.rs"), "").expect("write the library");
    fs::write(dir.join("tests/calls.rs"), CALLS).expect("write the calls");
    fs::write(dir.join("tests/names.rs"), NAMES).expect("write the name");
    fs::write(
        dir.join("features/a.feature"),
        "Feature: A\n\n  Scenario: one\n    Then it fails\n",
    )
    .expect("write the feature");
    fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).expect("copy the lock file");
    let target = repo.join("target/seam-user");

    // Without the feature neither call nor the name of the report compiles.
    project(&dir, repo, "");
    let out = cargo(&dir, &target)
        .args(["check", "--tests", "--keep-going", "--offline"])
        .args(["--color", "never"])
        .output()
        .expect("run cargo");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    for words in [
        "no method named `__unsupervised_run_with`",
        "no method named `__unsupervised_build_trials`",
        "no `RunReport` in the root",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }

    // With it they compile, run and say what they are.
    project(&dir, repo, &format!(", features = [\"{SEAM}\"]"));
    let run = |case: &str| {
        cargo(&dir, &target)
            .args(["test", "--test", "calls", "--offline", "--color", "never"])
            .env("CASE", case)
            .env_remove("RUST_BACKTRACE")
            .output()
            .expect("run cargo")
    };
    // The report's name, which only a compile can show.
    let out = cargo(&dir, &target)
        .args(["check", "--test", "names", "--offline", "--color", "never"])
        .output()
        .expect("run cargo");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    let line = |function: &str| {
        format!("gherkin-cargo-test: {function} was called: this part of the run is not supervised. Nothing judges how it ends, and it places no manifest. Only run() gives a verdict.")
    };
    for (case, function, manifest) in [
        ("run-with", "__unsupervised_run_with", false),
        ("trials", "__unsupervised_build_trials", false),
        ("run-with-manifest", "__unsupervised_run_with", true),
        ("trials-manifest", "__unsupervised_build_trials", true),
    ] {
        let out = run(case);
        let said = String::from_utf8_lossy(&out.stderr).replace('\\', "/");
        let lines = said.lines().filter(|l| *l == line(function)).count();
        assert_eq!(lines, 1, "{case}: {said}");
        if manifest {
            // At the caller's line.
            let call = format!("manifest(\"m\").{function}");
            let at = 1 + CALLS
                .lines()
                .position(|l| l.contains(&call))
                .expect("the call");
            assert_eq!(out.status.code(), Some(101), "{case}: {said}");
            assert!(
                said.contains(&format!("panicked at tests/calls.rs:{at}:")),
                "{case}: {said}"
            );
            assert!(
                said.contains("\nonly run() places a manifest\n"),
                "{case}: {said}"
            );
        } else {
            // The scenario fails under `run_with`, and nobody reads the report.
            assert_eq!(out.status.code(), Some(0), "{case}: {said}");
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A project whose second call of `run()` stands in a file with a line feed in
/// its name.
#[cfg(unix)]
const ODD_MAIN: &str = r#"use gherkin_cargo_test::{Features, StepRegistry};

#[path = "odd\nname.rs"]
mod odd;

fn main() {
    Features::new("features")
        .feature("a", |_: &mut StepRegistry<()>| odd::again())
        .run();
}
"#;

#[cfg(unix)]
const ODD_CALL: &str = r#"pub fn again() {
    gherkin_cargo_test::Features::new("features").run();
}
"#;

/// The line of a second call is one line, whatever the place holds: it crosses
/// from the copy to the supervising process as one line of the report. Only a
/// compiled file can give a call such a place, and Windows cannot name one.
#[cfg(unix)]
#[test]
fn a_second_run_from_a_file_with_a_line_feed_in_its_name_is_one_whole_line() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("gct-odd-name-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for folder in ["src", "tests", "features"] {
        fs::create_dir_all(dir.join(folder)).expect("make the project");
    }
    fs::write(dir.join("src/lib.rs"), "").expect("write the library");
    fs::write(dir.join("tests/calls.rs"), ODD_MAIN).expect("write the calls");
    fs::write(dir.join("tests/odd\nname.rs"), ODD_CALL).expect("write the module");
    fs::write(dir.join("tests/names.rs"), "fn main() {}\n").expect("write the other target");
    fs::write(
        dir.join("features/a.feature"),
        "Feature: A\n\n  Scenario: one\n    Then it holds\n",
    )
    .expect("write the feature");
    fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).expect("copy the lock file");
    project(&dir, repo, "");
    let out = cargo(&dir, &repo.join("target/odd-name"))
        .args(["test", "--test", "calls", "--offline", "--color", "never"])
        .env_remove("RUST_BACKTRACE")
        .output()
        .expect("run cargo");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(101), "{said}");
    let line = "gherkin-cargo-test: tests/odd\\nname.rs:2: error[second-run]: run() was called a second time in this process. One process gives one verdict, so the run is red. Call run() once, as the last act of main, and give each feature folder a test target of its own.";
    assert_eq!(said.lines().filter(|l| *l == line).count(), 1, "{said}");
    let _ = fs::remove_dir_all(&dir);
}
