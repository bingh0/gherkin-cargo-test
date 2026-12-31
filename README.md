# gherkin-cargo-test

**The smallest honest Gherkin runner for Rust.** Two boring dependencies, no
proc macros, no async, no framework — it turns `.feature` files into real
`cargo test` tests (one per scenario, via [libtest-mimic]), and it treats
every silence as a bug. About 10,000 lines of Rust in ten library files under
`src/`, and no generated code. The same library doubles as a
**feature-file linter** for projects whose runner is something else, with a
`gct-lint` command to run it — see
[the linter role](#the-linter-role--under-someone-elses-runner).

> **This is 0.13.0-rc.1, a release candidate.** Its names are frozen; its
> words can still change before 0.13.0. Cargo takes a release candidate only
> when it is named: `gherkin-cargo-test = "0.13.0-rc.1"`. The last stable
> release is 0.12.0. What is new, and what an upgrade changes:
> [the release notes](https://github.com/bingh0/gherkin-cargo-test/blob/v0.13.0-rc.1/docs/release-notes-0.13.0.md).

This is the Rust sibling of [gherkin-node-test] — same author, same grammar,
same philosophy, ported guard-for-guard. The feature files are portable
between the two: Gherkin is the language-neutral control layer.

[libtest-mimic]: https://crates.io/crates/libtest-mimic
[gherkin-node-test]: https://github.com/bingh0/gherkin-node-test

```toml
[dev-dependencies]
gherkin-cargo-test = "0.13.0-rc.1"

[[test]]
name = "features"
harness = false
```

Without `harness = false` cargo runs its own harness, which never calls `main`:
it prints `running 0 tests` and is green. The runner cannot see it. The
`#[test]` in the [quick start](#quick-start) can: it fails then, unless a name
filter leaves it out.

## Why another BDD tool

There is an excellent full Cucumber implementation for Rust —
[cucumber-rs](https://github.com/cucumber-rs/cucumber) — and if you want the
full standard, tag expressions, and living-documentation output, use it.

This crate exists for a different reason. It came out of an experiment in
**agent-driven development with strict BDD**: a workflow where a human writes
and owns the Gherkin feature files, and coding agents write essentially all of
the implementation. In that workflow the feature files aren't documentation —
they're the **control layer**. They're the one artifact the human actually
reads, audits, and carries between implementations (including across
*languages*: this crate parses its JS sibling's feature corpus unchanged).
Everything underneath is regenerable.

That inverts what matters in a test harness. When no human reads every line of
the code, the harness is the only witness — and the failure mode that kills
you is not a crash. It's a **false green**: a suite that says "all your
acceptance criteria hold" when some of them were never checked. Crashes get
fixed; silences compound.

False greens have specific, boring causes. Each one is a design decision here:

| How suites lie | What this runner does about it |
|---|---|
| The parser half-understands a construct and silently drops steps or table cells | Unsupported syntax is a **hard error with `file:line`** — doc strings, `Rule:`, ragged tables, a table row missing its closing `\|`, all of it. Never a best-effort parse. |
| A scenario with zero bound steps "passes" | Unbound scenarios register as *ignored* — and ignored is *reported as green*, so the runner **fails the suite** on any unbound step unless the feature is explicitly marked `.wip()`. Rewording one step can't silently un-test a feature. |
| A step matches two definitions and one silently wins | Ambiguity is **asserted against per feature**, as its own trial, for every step — even for `.wip()` features. |
| Step definitions collide across the suite's global namespace | There is no global namespace: **each feature gets its own registry and its own typed `World`**. An agent editing one feature structurally cannot break another's bindings — the type system enforces it. |
| A scaffolded step stub passes vacuously | Missing-step failures include a **paste-ready definition whose body panics** `pending`. You cannot paste your way to a false green. |
| A failing assertion leaks the temp dir / process it was about to clean up | `ctx.defer(f)` runs cleanup LIFO **even when a step panics**. The step failure outranks cleanup errors. |
| A typo'd `@skip` tag is silently inert | Misplaced tags, dangling tags, and near-miss tags (`@Skip`, `@ONLY`) are **loud errors**. `@only` itself is rejected loudly too — a silently inert (or silently *focusing*) `@only` is the worst tag failure mode; focus one scenario with `cargo test -- '<name>'` instead. gherkin-node-test (≥0.3) rejects it identically. |
| A step matcher that falls through silently | Steps are matched by a **registry with an unbound-step ratchet** — never by inline `if text.contains(…)` chains, where an unmatched step is a silent no-op. |
| A pattern matches a part of a sentence, so a reworded step still binds | A pattern must start with `^` and end with `$`. Any other form is refused where it is defined: [`error[whole-sentence]`](#whole-sentence-patterns). |
| A character nobody can see changes what a line of a feature file says | A feature file that holds one is refused, and nothing of it runs: [`error[invisible-character]`](#refused-characters-and-files-that-are-not-utf-8). |
| Two scenarios share one test name, and a name filter runs the wrong one | The folder is refused: [`error[duplicate-test-name]`](#feature-names-and-test-names). Two scenarios of one file with one title fail a check of the runner's own. |
| A step ends the process with a success code, and the scenarios after it never run | `run()` runs the scenarios in a second process and judges how it ended: [`error[early-exit]`](#a-supervised-run). |
| A scenario is left out on a host that cannot run it, and the report cannot tell it from one that ran | The scenario is tagged `@needs:<name>`, the project declares the need, and the manifest records [`unmet`](#host-needs-a-scenario-this-host-cannot-run). |

The same properties are exactly what a coding agent needs, because agents act
on error output: a located `file:line` error, a failure message containing the
snippet that fixes it, a ratchet that converts silent decay into a red test.
And Rust adds its own layer — the compiler checks every step definition's
types against the feature's `World` before anything runs.

Because scenarios compile into `cargo test` trials, there is no second
toolchain: one command runs unit tests and acceptance criteria together, with
name filtering (`cargo test -- 'Counter'`) and CI integration inherited from
Cargo itself. [cargo-nextest] works too: only the opt-in
[run manifest](#the-run-manifest) is refused there (one red trial naming the
fix), and its other limits are under [Known limits](#known-limits).

[cargo-nextest]: https://nexte.st

The guards above are the mechanical floor. How a suite lies *above* that
floor — green and hollow (`cino:`, completion in name only) versus never
written at all (`blind:`) — is mapped once, with an address, a tell, a
catch and dated specimens, in the JS sibling's
[failure ladder](https://github.com/bingh0/gherkin-node-test/blob/main/docs/failure-ladder.md); this crate adds no copy.

## Quick start

```
features/
  counter.feature
tests/
  features.rs
```

```gherkin
# features/counter.feature
Feature: Counter
  Scenario: increment once
    Given a counter at 0
    When I add 5
    Then the counter is 5
```

```rust
// tests/features.rs      (harness = false in Cargo.toml, see above)
use gherkin_cargo_test::{Features, StepRegistry};

#[derive(Default)]
struct Counter {
    count: i64,
}

fn counter_steps(reg: &mut StepRegistry<Counter>) {
    reg.define(r"^a counter at (\d+)$", |ctx, args, _| {
        ctx.world.count = args[0].parse().unwrap();
    });
    reg.define(r"^I add (\d+)$", |ctx, args, _| {
        ctx.world.count += args[0].parse::<i64>().unwrap();
    });
    reg.define(r"^the counter is (\d+)$", |ctx, args, _| {
        assert_eq!(ctx.world.count, args[0].parse::<i64>().unwrap());
    });
}

// Fails when Cargo.toml lacks `harness = false`: cargo's own harness then
// runs this one test and never calls `main`.
#[test]
fn harness_false_is_missing() {
    panic!("add `harness = false` to this target in Cargo.toml: its main never ran");
}

// `-> !`: a `main` that returns early, or forgets `.run()`, does not compile.
fn main() -> ! {
    Features::new("features")
        .feature("counter", counter_steps)   // feature basename → step definer
        .run()
}
```

```sh
cargo test
```

The `#[test]` and `-> !` are two guards against a green that the runner cannot
see: a target without `harness = false`, and a `main` that never reaches
`run()` ([Known limits](#known-limits)).

Each scenario becomes one trial named `Feature :: Scenario`. A fresh `World`
(`W::default()`) is created per scenario; `Background` steps run before each
one. Alongside the scenarios, the runner registers the guard trials described
above (ambiguity, unbound steps, orphaned definer keys). `run()` runs them all
in a second process and watches how it ends: see
[A supervised run](#a-supervised-run).

If a step is missing, the guard failure hands you the definition:

```
FAILED: counter :: step definitions are complete and unambiguous
  unbound steps would register as ignored (reported green); bind them or mark 'counter' as .wip():

  // I add 5
  reg.define(r#"^I add (\d+)$"#, |ctx, args, table| {
      panic!("pending: implement this step");
  });
```

## Running one scenario by name

`cargo test -- "<filter>"` runs the trials whose name contains the filter.
The name is the one `--list` prints, kind label included, so `"[skip]"`
selects the skipped trials. `--skip "<pattern>"` leaves out the trials whose
name contains the pattern. libtest answers a mistyped filter with
`ok. 0 passed` and exit 0 — green, having observed nothing. This runner does
not:

- **A filter or `--skip` under which no scenario ran fails the run**, and the
  message names the filter, the skip patterns and the feature directory. Exit
  status is 101. `--ignored` and `--include-ignored` change nothing here:
  under them a parked scenario really runs, and one that ran counts.
- **The runner's own check trials don't count.** A filter that matches only
  `counter :: step definitions are complete and unambiguous` passes that
  check and is still refused: no scenario was observed.
- **A filter matching only parked scenarios says so.** If it matched a
  scenario and none ran, because each is `@skip` or unbound and stays parked,
  the message reads "matched only ignored scenarios ... no scenario ran".
  Under `--bench` no scenario runs, so a filter that matches a scenario this
  host can run gets this message too (beside `--ignored`, only a filter that
  matches a parked one does), and one that matches only a check of the runner's
  own reads "ran no scenario". If every scenario it matched is one this host cannot run, the
  refusal is `error[all-unmet]` (see
  [Host needs](#host-needs-a-scenario-this-host-cannot-run)).
- **A failed trial outranks the refusal.** The run is already red, and
  libtest's failure says why.
- **Not refused: `--list`, and cargo-nextest.** `--list` runs nothing; a
  selection that lists nothing prints a note and fails nothing. One exception:
  when a feature file or the folder has a [named refusal](#named-refusals)
  other than `all-unmet` and `unused-need`, or a [fault of a file or of the
  folder](#faults-of-a-file-or-of-the-folder), `--list` prints the list, then
  the fault, and ends with exit status 101. nextest runs every trial in its own
  process with `--exact`, so there "this process ran no scenario" is the normal
  case; the exemption needs a nextest variable and `--exact` both. It does not
  cover a process that reached only a scenario this host cannot run, without
  `--ignored` or `--include-ignored`: that one is red.
- **One filter per run.** A second positional filter is refused before any
  trial runs, naming every filter in the order given, with exit status 2.
  After a bare `--` every argument is a filter. libtest would OR them; this
  harness takes one, so run them one at a time.

The guard is per test target, because one process sees only its own trials.
`cargo test -- "<filter>"` hands the filter to every test target, so with two
runner targets the one that does not hold the scenario is refused, and cargo
stops there. Name the target:

```sh
cargo test --test design -- "<filter>"
```

A green run under a filter or `--skip` does not say that it was a selected
run, nor which scenarios it left out; only the harness's count (`filtered
out`) shows it.

## Running the suite

This section is for a project starting on this runner, and for the build agent
that works in it. It assumes nothing about the machine: every number that
depends on hardware is read from the machine, never written into the
repository. Except where it names a flag or a file of this crate, it describes
practice, not runner features.

### The loop

- **While working**, run one scenario or one feature: one name filter, with the
  test target named (`cargo test --test <target> -- "<Feature> :: <Scenario>"`,
  or a substring of it). The filter rules are in
  [Running one scenario by name](#running-one-scenario-by-name).
- **Before handing work back**, run the whole suite, once.
- **Run long commands in the foreground with a time limit** (for example
  `timeout`). Do not start a background run and then loop, sleeping and
  checking: with a limit in the foreground, a run that died is found at once.
- **If the project has a mutation check**, run during a stage only the mutants
  for what changed, each against its named target scenario. Before a release,
  run the whole table once. This crate has no mutation runner; the project's own
  scripts do it.

### What a faster suite is for

Mutation proves one thing: that a scenario's bindings observe something. Doctor
the world, and the scenario goes red. It says nothing about three other ways a
green suite lies:

- an assertion whose ground truth the build itself wrote;
- a code path the scenarios never drive;
- input written in a foreign system's name, with no recording of that system.

Spend the time a faster suite saves on those. Assert what the system on the far
side observes. Replay a recorded foreign input through the installed entry
point. Count an "every" or "never" claim against the foreign system's own list
or record. A report that ran only mutation says it checked one thing; say so.
The [failure ladder](https://github.com/bingh0/gherkin-node-test/blob/main/docs/failure-ladder.md)
maps these.

### Harness habits that prevent false reds

These apply to projects whose scenarios drive real software: processes,
sockets, files. All of them are in the project's own harness code.

- **Give every test layer its own `HOME`, temporary folder and tool-state
  folder, from the first commit.** A unit layer that kept the real home folder
  once wrote into its owner's real configuration.
- **Keep anything the run must keep or share outside any folder the harness
  makes private:** logs, reports, a lock folder, the cargo target folder
  itself. A harness that gives each run a private `/tmp` makes a build folder
  under `/tmp` vanish, and the re-run test binary is then not found.
- **Use one time factor for waits**, set per machine and multiplied into the
  project's default; 1.0 means no change. A wait for something to happen may
  scale up or down. A check that something does *not* happen within a window
  must never scale below the length its author wrote. Better, wait for a later
  event that can only follow the forbidden one, then assert the forbidden one
  was not seen.
- **Write a fixture executable through a child process** (`cp`, for example),
  when a test process writes an executable and then runs it. If a thread holds
  the file open for writing while another thread forks, the exec fails with
  "Text file busy". This is for fixtures only: a product that itself writes and
  runs a program has the same race, and its own code must stay under test.
- **Read a cap on a scarce resource from an environment variable, with a
  default, and print it at the start of the run.** The resource is live
  sessions or containers, and the cap lives in the harness. A cap set once in a
  constant and never measured again set one project's suite time for weeks.

### Waiting

`gherkin_cargo_test::harness` is the one way to wait, so a project writes no
waiting code of its own.

- `wait_for(what, base, predicate)` and `wait_for_some(what, base, probe)`
  poll until the thing happens, up to `patience(base)`: `base` × the project
  default (`Features::patience_default(f)`, 1.0 when not set) × the machine's
  `ABDD_TIME_SCALE`. They return at the first poll that sees it. Polls are up
  to 100 ms apart, so the return can lag the event by that much, and a
  condition that is true only between two polls is missed: the predicate
  should observe something that stays true once it happens (a record, a file,
  a counter). A predicate is never interrupted, so one that takes longer than
  the limit makes the wait overrun by that much; the expiry message reports
  the real elapsed time. A limit too large to be a deadline fails at once with
  `cause: harness`.
- A check that something does *not* happen runs its whole window, so the
  window never shrinks: `absence_window(base)` is `base` × `max(1, ABDD_TIME_SCALE)`,
  and the project default does not apply. `absent_for(what, base, forbidden)`
  watches for that window. Prefer `absent_until(what, forbidden, sentinel_what,
  base, sentinel)`: it waits for a later event that can only follow the
  forbidden one, then checks. `forbidden` must read something that stays
  (a record, a file, a counter); a poll can miss a transient.
- `harness_error(message)` fails a step as the harness's fault: a fixture that
  would not start, a port it could not bind.
- Settings come from `ABDD_TIME_SCALE` (a multiplier; 1.0 when unset, and
  anything but a number from 0.01 to 1000 is an error) and, only when
  `ABDD_MACHINE_ENV` names one by an absolute path, a settings file. An empty
  or blank value in the environment counts as unset. The file may be a
  general env file: only lines that begin with `ABDD_` (after an optional
  `export `) are read, and no message ever quotes any other line. On those
  lines a value is quoted (`'…'` or `"…"`, which may hold `#`) or runs to the
  first `#`; anything else is an error naming the file, line and name. The
  environment wins over the file. Nothing is read from a home folder. The
  project default (`patience_default`) must also be from 0.01 to 1000.
- A step that fails because a wait ran out, or through `harness_error`, gets
  `  cause: patience` or `  cause: harness` after its role line. The mark is
  matched to the failure's message text, so a step that catches the panic and
  panics again with the identical text keeps the cause. Like the
  role, it is information only: it changes no verdict. Call these functions
  on the step's own thread; a wait that expires on a helper thread loses the
  cause.
- When a project default is set, `ABDD_TIME_SCALE` has a value, or
  `ABDD_MACHINE_ENV` names a file (even one that sets nothing), `run()` prints
  one line to stderr first, for example
  `gherkin-cargo-test: patience x3 (default 3 x machine 1); ABDD_TIME_SCALE unset`.
  With none of these, a run prints nothing new. A bad setting that the first
  process of the run reads stops any project's run there, before any trial,
  with exit status 2, whether or not the project uses `harness` (one that only
  the second process has does not: [Known limits](#known-limits)).

### Debug-build hot spots

Tests run debug builds. In the project's `Cargo.toml`,

```toml
[profile.dev.package."*"]
opt-level = 3
```

optimises every dependency and leaves the project's own crates as they are. It
also covers the regex matching this runner does for every step. Measured on one
project (539 trials, 1,389 step definitions) on one machine:

| | Default | Dependencies at opt-level 3 |
|---|---:|---:|
| Clean build | 11.1 s | 23.3 s |
| Rebuild after a step-file edit | 0.71 s | 0.71 s |
| Runner start-up (`--list`) | 0.61 s | 0.12 s |

For one hot crate, `[profile.dev.package.<crate>] opt-level = 3` works too.
Either way the hot function must not be generic (`&mut dyn Read`, not
`impl Read`): a generic function is compiled in the crate that calls it, at
that crate's opt-level, and the setting does nothing (measured once: 2.39 s
unchanged, against 0.23 s after the fix). Code in the project's own crate is
not covered; move it into a crate of its own. Set `opt-level` only. Never turn
off `debug-assertions` or `overflow-checks`: they change what is tested.

### Lint from the first commit

Run `gct-lint --strict` in CI, installed at the same version as the runner the
project pins, so findings never pile up. The command is described in
[From the command line](#from-the-command-line-gct-lint).

One rule goes with it. When strict lint flags a vague Then, the fix is a
stronger binding, or a recorded ruling that narrows the promise. Rewording the
step down to what the binding already proves narrows the contract quietly.

### How many runs at once

A suite that drives real software is heavy in memory and often mostly waits.
How many runs fit at once is a property of the machine, not of the repository,
so do not put a count in the repository. Read it from the machine's
environment, count every agent's runs together, and when in doubt run one at a
time. The names shared with gherkin-node-test are `ABDD_HEAVY_JOBS` (heavy runs
at once, across all agents) and `ABDD_TIME_SCALE` (the time factor for waits,
above). They are conventions for the project's harness and scripts to read. Every
`ABDD_` name, what it means and who reads it is listed in one place, the
[machine settings](https://github.com/bingh0/gherkin-node-test/blob/main/docs/machine-settings.md)
page in the sibling's repository. Too many at once makes tests fail from load, and those failures look
exactly like real ones. Measured on one project: the same 24 mutation checks
at 6 at once instead of 4 produced 14 extra failing scenarios, most of them
one ordinary assertion. This runner reads `ABDD_TIME_SCALE` (and
`ABDD_MACHINE_ENV`, see [Waiting](#waiting)); it does not read or enforce
`ABDD_HEAVY_JOBS`.

### Raising a limit

Raise a limit (threads, a harness cap, runs at once) only after repeated green
whole runs at the new value, under the load it will really see. Write the
measurement where the number lives.

### A long run started as a service

Where a service manager starts the run (for example `systemd-run --user` on
Linux), the run gets the service's limits, not the shell's. On one machine the
default of 1,024 open files killed a long run in its first minutes. Do one
short dry run under the same limits first.

### A block for the project's AGENTS.md

A build agent starting a project copies this block into the project's own
`AGENTS.md` (or `CLAUDE.md`) itself, fills in the target names, and keeps it
short; this README stays the source for the reasons.

```markdown
## Running tests
- One filter per run, and name the target:
  `cargo test --test <contract-target> -- "<Feature> :: <Scenario>"`
  (`<design-target>` likewise).
- A filter or `--skip` that ran no scenario fails the run. A red there means
  the selection is wrong, not the code.
- Run the whole suite once before handing work back.
- Run long commands in the foreground with a time limit, never in the
  background with a sleep loop.
- Give each test layer its own HOME and temporary folder.
- Wait only through `harness::wait_for`, `absent_until` and `absence_window`
  (`ABDD_TIME_SCALE`, 1.0 when unset). A window that checks something does not
  happen never shrinks below its written length.
- Start no more heavy runs at once than the machine's limit (`ABDD_HEAVY_JOBS`),
  counted across all agents. When it is unset, run one at a time.
- Run `gct-lint --strict` before committing a `.feature` change.
- Fix a vague Then with a stronger binding or a recorded ruling. Never reword
  it down to what the binding already proves.
- Raise a limit only after repeated green whole runs at the new value.
- Mutation is one check. A report says which checks it ran.
```

## The binding ratchet

That guard failure is half of the design's central mechanism. The other half
is `.wip()` — together they form a **ratchet**: binding coverage (the fraction
of your feature files' steps wired to executable code) can move forward
freely, and can never slip backward silently.

The decay path the ratchet closes is induced by *normal editing*, not by bad
tests: reword one step in a `.feature` file and its regex no longer matches;
the scenario becomes unbound; the runner registers it as an ignored trial —
which `cargo test` **reports as green** — and a feature you believed was
tested is now tested by nothing, with no signal emitted. In a workflow where
feature files are edited constantly (by you or by an agent), that path would
be exercised weekly.

So the guard fails the suite on *any* unbound step, and `.wip(base)` is the
one sanctioned exception:

- **Bootstrapping**: mark a new feature `.wip()` and bind steps one at a
  time. Its unbound scenarios still *register* — visibly, as `[unbound]`
  ignored trials — they just don't fail the suite. Honest green, with the
  debt on display. In 0.13.0 a run in which every scenario is held or `@skip`
  is green, and no line says that nothing ran; from 0.14 such a run is red.
- **The click**: when the last step binds, remove the `.wip()` call. That's
  the pawl dropping into the next tooth — from this commit forward the
  feature cannot silently lose coverage again.
- **Backward motion is loud in exactly two ways**, both reviewable diffs:
  the suite goes red (with a paste-ready, panicking definition per missing
  step), or someone re-adds `.wip()` — a one-line, grep-able confession in
  the test file. There is no third path.

`.wip()` is therefore a **debt register**: `grep wip tests/features.rs` tells
you exactly which features are not yet fully enforced. It relaxes *only*
unbound-ness — ambiguity stays a hard error even for wip features ("not
fully bound yet" never means "allowed to be ambiguous").

### Scenario-scoped wip

`.wip(base)` holds a *whole* feature open — the right grain while
bootstrapping, but too coarse for a feature that is 10/12 bound with two
scenarios waiting on an interface that doesn't exist yet. Wip-ing the whole
feature would relax the ratchet for the ten bound scenarios too. So the
register has a second grain:

```rust
Features::new("features")
    .feature("smoothing", smoothing_steps)   // 10/12 bound
    .wip_scenarios("smoothing", [
        "resumes after a gap",               // by SOURCE title — an outline's
        "streams the tail <mode>",           //   title covers every expanded row
    ])
    .run()
```

The named scenarios register as ignored exactly like whole-feature wip; every
*other* scenario in the feature keeps the full can't-silently-lose-a-binding
guarantee. Two properties keep the finer grain honest:

- **Scenario wip means "expected-unbound", never "skip".** A listed scenario
  whose steps all happen to be bound runs normally — this lever cannot
  suppress executable code. To pend it, leave its distinguishing step
  unbound; there always is one (the step touching the unbuilt interface).
- **Both wip shapes are ratcheted against rot.** An entry whose feature — or
  scenario — has become fully bound *fails the suite* until the entry is
  removed: an allowlist that could go stale silently would hold the ratchet
  open for nothing. Likewise an entry naming a feature or scenario that no
  longer exists fails loudly; renaming can't strand debt off the register.

Under a wip'd feature, the `[unbound]` trials you see are exactly the ones the
register declares — a reviewer can tell "intentionally pending" from
"someone broke a binding" by grepping the entry.

Three companion rules seal the ratchet's other entrances: the orphan-definer
guard (renaming a `.feature` file can't silently strand its steps),
skip-still-binds (`@skip` means "don't run", never "don't bind" — otherwise a
tag would be a hole in the ratchet), and the unused-definition guard, the
ratchet's dual: a definition no scenario consumes is a failing trial naming
the pattern and its feature. The pair holds the ledger taut from both sides —
the ratchet catches scenarios without definitions, the guard catches
definitions without scenarios; the guard carries no register of its own,
because the sanctioned way to keep a definition is to write the scenario it
serves and hold *that* in the wip register.

The ratchet is also this crate's honest replacement for tag-based scenario
exclusion (cucumber's `excludeTags`): scenarios awaiting data or a pending
experiment simply stay unbound under a `.wip()` feature — or, finer, under a
`.wip_scenarios()` entry naming exactly them — visible as ignored, never
silently green, and demanded by the guard the moment the marker comes off.

## A supervised run

`Features::run()` runs the scenarios in a second process. The process that
cargo starts is the **supervising process**: it runs no scenario. It starts
the same test binary again, with the same arguments, environment and standard
streams. That second process is the **copy**, and it runs the tests. When the
copy has ended, the supervising process judges how it ended and exits with the
verdict. Nothing turns the supervision off.

`run()` ends the process, so nothing in `main` runs after it (a panic that
leaves `run()` in the second process, such as a definer's own, and that `main`
catches is the one exception, and the run is red). To set something up once and
to clean up after the whole run, start the test binary from a process of your
own, and clean up when it has ended:

```rust
use gherkin_cargo_test::{Features, StepRegistry};
use std::process::Command;

fn counter_steps(_: &mut StepRegistry<()>) {}

fn main() -> ! {
    if std::env::var_os("SUITE_IS_SET_UP").is_none() {
        // Set up here.
        let status = Command::new(std::env::current_exe().expect("the test binary"))
            .args(std::env::args_os().skip(1))
            .env("SUITE_IS_SET_UP", "1")
            .status()
            .expect("start the run");
        // Clean up here.
        std::process::exit(status.code().unwrap_or(101));
    }
    Features::new("features")
        .feature("counter", counter_steps)
        .run()
}
```

The reason is one false green. A step that calls `std::process::exit(0)` ends
the process at once: no later scenario runs, no failure is printed, and cargo
sees a success. A process cannot judge its own exit. A second process can.

A second call of `run()` comes before every row but the first two:
`error[second-run]`, exit status 101, however else the copy ended
([One run for each process](#one-run-for-each-process)). Where the copy cannot
report the call, it says that line itself, and then ends as at
`copy-report-failed`. Where the supervising process cannot read the report, it
knows only of a second call that it saw itself.

| How the copy ended: the first row that fits | The run |
|---|---|
| it could not start | red, exit status 101, and no scenario ran: `error[copy-start-failed]` |
| the system does not say how it ended | red, 101: `error[copy-end-unknown]`, with the system's reason; no manifest is placed |
| stopped by a signal | red, 101: `error[copy-stopped]`, with the signal's number |
| in any other way, and the supervising process cannot read the report of the copy | red, 101, or the copy's own code where that is not 0: `error[copy-report-failed]`, with the system's reason; no manifest is placed |
| with another code than 0, before it finished | red, with that code: `error[copy-stopped]` |
| with code 0 while a scenario was running, or after a scenario failed | red, 101: `error[early-exit]`, naming every scenario that was running, or else the scenario that failed first (on several threads, the first failure the copy reported) |
| with code 0 when none was running and none had failed, and a check of the runner's own had failed | red, 101: `error[early-exit]`, "after the runner's own check … had failed", naming the check that failed first (on several threads, the first reported) |
| with code 0 in a run that was red already: a named refusal, or a fault of a file or of the folder, is on record and no check has shown it failing, or the copy was about to end with another code | red, 101: `error[copy-stopped]`, "ended with code 0" |
| with code 0 before it had counted its tests: `main`, a definer or the check of a need ended it | red, 101: `error[copy-stopped]`, "ended with code 0" |
| with code 0 between two scenarios or before the first, when not every scenario that was to run had run | red, 101: `error[early-exit]`, "before every scenario had run" |
| with code 0 when every scenario that was to run had passed, and a check of the runner's own that was to run had not ended | red, 101: `error[early-exit]`, "before every check of the runner had run", also where the run owed a manifest |
| with code 0 when no scenario was to run, every check of the runner's own that was to run had ended, and the run owed no manifest | red, 101: `error[copy-stopped]`, "ended with code 0" |
| with code 0 when every scenario that was to run had passed, and every such check had ended | green, with no line. Red when the run owed a manifest, which is then not placed (`error[unplaced-manifest]`) |

A run cut with code 0 and not red already, in which a scenario or a check of
the runner's own was still due, says `early-exit`; `unplaced-manifest` is for a
run in which only the placing was left.

The line comes from the supervising process, after the copy's own output
(a copy that refuses to run says `copy-start-failed` itself):

```
gherkin-cargo-test: error[early-exit]: the process ended early, with code 0, while the scenario "Counter :: increment once" was running. The run is red. Remove the exit call, or let the step fail.
```

A check of the runner's own is one of the tests the runner adds to the
scenarios, such as `counter :: step definitions are complete and unambiguous`.
Only the checks and the scenarios that the run was to run count: under a name
filter, `--skip`, `--exact` or cargo-nextest, one that the selection leaves
out is not waited for. A run owes a manifest when `.manifest(...)` asked for
one and the run is a [full run](#the-run-manifest). In any other run an early
end is judged as if no manifest was asked for.

What a project must know:

- **The code before `run()` in `main` runs twice**, once in each process. A
  definer (the function given to `.feature`) and the check of a
  [need](#host-needs-a-scenario-this-host-cannot-run) run in the copy only.
  Keep work that must happen once (taking a port or a lock, creating a
  folder) out of `main`.
- **The two processes must run the same thing.** The copy starts in the folder
  `main` had at `run()`, and `main` runs again there. Before any scenario runs,
  each process takes the feature files (their names and their text), the real
  place of the manifest, the names given to `.feature`, `.wip`,
  `.wip_scenarios` and `.need` (with the explanations), and whether
  `.every_need_met()` was called. The copy runs nothing where it comes to
  `run()` in another working folder than the first process, or where one of
  those differs from the first process's: the run is red
  (`error[copy-start-failed]`, and the line says what differs), and no manifest
  is written. So let `main` take every path it uses, and the folder it changes
  to, from `env!("CARGO_MANIFEST_DIR")` or from another fixed path, and none
  from the working folder (a relative path such as `features` is fine where
  `main` does not change that folder). A temporary folder needs one path for both
  processes, made with `create_dir_all`, if `main` changes to it or places a
  manifest in it: two runs at once then share it. A temporary folder of its own
  in each process that only holds the same feature files is not refused: the
  folder's place is not compared, so any other folder with the same files is
  run in its stead, and the manifest's rows name that folder. No time factor
  is compared.
- **A feature file that changes is refused.** A `main` that writes a feature
  file with a time or a random value in it writes another text in each process,
  and the run is refused. So is a run in which a feature file is saved between
  the first process's reading and the second's comparison: run it again. A file
  saved after the second process has compared is not compared, and that process
  reads the files more than once: a file changed in that time can get past the
  checks over all the files (names that collide, need tags). So write no
  feature file from a definer or a step. An order of the names that differs
  from one process to the other (from a `HashMap`, say) is no difference.
- **Where a move cannot be followed twice**, the change fails in the second
  `main` itself: if `main` then panics or exits, the run is red
  (`copy-stopped`), and what `main` printed stands above that line.
- **A change of folder in a definer or a step comes after `run()` has listed
  the feature folder.** A definer and a step run in the copy only. Give the
  feature folder and the manifest as paths from the package folder
  (`sub/features`), also where they were relative to the folder changed to. A
  definer runs once for each feature and a step once for each scenario that has
  it, and the working folder is the whole process's: change it there only to a
  folder that comes out the same each time.
- **What `main` takes for its steps from the working folder before it moves is
  not seen** (a program's path, a settings file): the second process takes it
  from the new folder, and nothing is refused: see
  [Known limits](#known-limits).
- **Keep `GCT_SUPERVISED_RUN`.** By this environment variable the copy knows
  that it is supervised. Every process a step starts inherits it. A `main`
  that clears the environment must keep it: without it each copy starts
  another copy, and after 32 of them the run is refused
  (`error[copy-start-failed]`; one exception is under
  [Known limits](#known-limits)). Nothing but the runner should set it.
- **The temporary folder must lie outside the project**, be writable, and have
  a path that is valid UTF-8. The runner keeps one small file there while a
  run starts. A temporary folder inside the project is refused
  (`error[copy-start-failed]`): a run leaves nothing in the project but its
  manifest.
- **A debugger or a profiler** attached to the test binary sees the
  supervising process. Tell it to follow the child process.
- **The cost**, measured on one machine: one to four milliseconds for a run,
  one reading of every feature file in each process for the comparison, and
  whatever `main` does before `run()`, twice.

What supervision does not see is listed under [Known limits](#known-limits).

### One run for each process

`run()` ends the process, and a second call in one process is refused
(`second-run`). A call that would have come after the first run ended is never
made, and nothing says so: a loop that calls `run()` for each folder runs the
first folder only. Call `run()` once, as the last act of `main`, and give each
feature folder a test target of its own. In the first process a panic inside
`run()` ends the process at once with status 101, so code of `main` after a
`catch_unwind` around `run()` does not run.

### The feature `__unsupervised`

It is for the proofs of this crate, not for a project. The name begins with two
underscores, which marks it as not for projects, and docs.rs does not list such
a feature. It puts two hidden functions in the build, `__unsupervised_run_with`
and `__unsupervised_build_trials`, which run or build the scenarios in the
caller's own process. Nothing is supervised there: nothing judges how that part
of the run ends, an ignored report is green over a failed scenario, and a
manifest asked for is a panic. Each call prints a line on standard error:

```
gherkin-cargo-test: __unsupervised_run_with was called: this part of the run is not supervised. Nothing judges how it ends, and it places no manifest. Only run() gives a verdict.
```

(with the name of the function that was called; twice where `main` calls it
before `run()`, once from each process). Cargo joins the features of a
workspace: under `cargo test --workspace`, a member that never asked for this
one has it when another member asks. No mark in the manifest says that a build
has these functions.

## The run manifest

Everything above makes a run that *happens* honest. It cannot make a run
happen: a feature directory nobody points a runner at is green by absence —
spec present, enforcement quietly missing, invisible in any diff of the
feature files. The fix is one written sentence per run: **the runner writes
down what ran, so a reader can notice what didn't.**

```rust
Features::new("features")
    .feature("counter", counter_steps)
    .manifest("features/run-manifest.ndjson")   // opt-in, one per feature dir
    .run()
```

Every registered scenario becomes one NDJSON row — sorted, fixed key order,
**byte-compatible with the node sibling's manifest** (same escaping, same
code-point sort, same six statuses):

```json
{"file":"counter.feature","title":"increment once","status":"passed"}
{"file":"counter.feature","title":"resumes after a gap","status":"unbound"}
{"file":"counter.feature","title":"streams the tail live [1]","status":"skipped"}
```

Commit the manifest. A tool (or a reviewer) joining it against the
`.feature` files in the tree sees the silent class structurally: a feature
file with no rows in any manifest is coverage that isn't running.

The contract, held deliberately small (`ManifestRecorder` in the source
carries the full rules):

- **Rows are `{file, title, status}` and nothing else.** No timestamps, no
  durations — the bytes change only when results change; *when* comes from
  the commit that touched it. Identity is path + title (outline rows land
  individually, `title [n]`); there is no invented ID scheme. `file` is
  recorded **relative to the manifest file's own directory** — the account
  must not change with the machine or checkout path that produced it, so an
  absolute feature-dir argument never leaks machine paths into committed
  bytes, and downstream joins stay portable. One exception: on Windows, a
  feature folder on another drive than the manifest has no relative path, and
  its rows hold the whole path.
- **Statuses are run-mode-independent.** `passed`/`failed` come from
  execution; `skipped` (@skip), `unbound` and `unmet` (a scenario tagged
  `@needs:<name>` on a host that lacks the need) come from *registration* — a
  normal run and an `--include-ignored` run that passes write identical bytes,
  even though the latter executes parked bodies. `todo` comes from execution
  too, safely: the @todo inversion runs on every mode, so the row is
  deterministic — `todo` means *declared and still failing*, and a stale
  @todo (one that passes) writes `failed`, so a red run's account explains
  the red.
- **Every account opens with `{"run-manifest":1}`** — an in-band schema
  declaration, so the file explains itself with no other context. The key
  names the format, not the tool: the node sibling writes byte-identical
  accounts. The version bumps only on a change that would mislead a
  version-1 reader.
- **Only a full run places it.** A full run has no name filter, no `--skip`,
  no `--ignored`, no `--list` and no `--bench`; `--include-ignored` is one.
  Any other run leaves the previous manifest untouched, also where it left no
  scenario out. The manifest is placed once, at the end of a run in which the
  outcome of every scenario that can run was observed. An empty feature
  directory is refused outright (one failing trial naming the path — a
  zero-scenario run must be loud, not a green file). A folder whose scenarios
  are all `@skip` or held with `.wip` is another matter: in 0.13.0 that run is
  green, its manifest is placed, and no line says that nothing ran. It is to be
  red from 0.14. A feature that fails to read or parse turns the manifest off
  entirely: an account omitting its rows would be absence-shaped.
- **cargo-nextest is refused loudly.** The manifest needs one process to
  observe the full run; nextest runs one test per process, so no process
  ever can — silently never writing would be the exact class the manifest
  exists to expose. Detected via nextest's env vars, the refusal is one
  registered failing trial naming the fix (run the manifest lane under
  `cargo test --test features`); every scenario still runs. Honest limit: an
  unknown process-per-test runner without those env vars falls back to
  never-writing — write-on-complete at least guarantees it never writes a
  partial account.
- **The runner stays stateless.** No manifest is read back, nothing gates on
  the manifest, registration is unchanged. Beside the manifest the runner
  reads only its own temporary files: `<manifest>.pending`, to see that a file
  of that name is its own, and what a killed run left, to clear it. Failure
  history and change dating are derivable by downstream tooling from the
  committed manifest's git history.
- **Manifests can differ between hosts** that do not all have the same
  [needs](#host-needs-a-scenario-this-host-cannot-run).

### When the manifest is placed, and when it is withheld

The edge of the verdict, in one sentence: **the verdict covers what a step
returned or awaited, and the process's exit; it does not cover work the step
detached.**

- **Written beside, then moved in.** The copy (see
  [A supervised run](#a-supervised-run)) writes the account to
  `<manifest>.pending` beside the manifest. When the copy has ended by itself
  with every outcome recorded, the supervising process writes the same account
  to a second temporary file, renames it over the manifest and removes the
  pending file, so a reader finds the whole old manifest or the whole new one,
  never a fragment. A file under the pending name that does not carry the runner's
  mark is not touched: `error[foreign-pending-file]`, and no scenario runs
  (under cargo-nextest it is not refused: [Known limits](#known-limits)).
- **Ignore two patterns in git**: `*.ndjson.pending` and `*.ndjson.pending.*`.
  A killed run, a failed placing, an exit or a refusal that a left-over thread
  makes after the copy wrote it, a second call of `run()` that comes after the
  copy wrote it, an end of the copy that the system does not report
  (`copy-end-unknown`), a last report that cannot be written, or a report that
  the supervising process cannot read (`copy-report-failed`, both) leaves
  `<manifest>.pending`. A run that is killed, or
  ended by another of its threads (with an exit or a second call of `run()`),
  while it writes one of its files can leave `<manifest>.pending.<id>`, where
  `<id>` tells runs apart and is no secret (it comes from the hash seed that
  the standard library takes from the operating system today, which that
  library does not promise). The next run that places the manifest removes the
  first, and the second once it is more than 60 seconds old, by the distance of
  its modified time from this machine's clock (on Windows, only when no other
  program has it open); a younger one may be the file of a run that is still
  writing. A run that leaves scenarios out (one under a name filter, for
  example) leaves both where they are.
- **When.** After the copy has ended. So code that reads the manifest inside
  the run that writes it (a step, a cleanup) finds no manifest of this run:
  read it after the test process has ended.
- **A red run places it only with a `failed` row.** The `failed` rows explain
  the red. Where a test of a full run failed and no row reads `failed` (a
  failing check of 0.12.0: `@only`, a duplicate title in one file, a definer
  with no feature file, a `.wip` or `.wip_scenarios` entry that is stale or
  names nothing, an unused definition, a sentence with no step code; or a test
  of a parked or unmet scenario that `--include-ignored` made fail), the
  manifest is withheld, an older one stays, and, where nothing else withholds
  it, the run says so: `gherkin-cargo-test: the manifest <path> was withheld:
  the run is red and no row of it reads failed. A manifest already in that
  place is not this run's.` The manifest is withheld with no such line where
  this host can run no scenario of the folder and at least one is unmet, at a
  fault of the folder, beside a feature file that cannot be read or parsed, and
  after a named refusal other than `unmet-scenario`. It is also withheld
  without one after a World's `default` panicked, or its `drop` panicked after
  a step or cleanup had failed: that scenario gets no row, and this holds where
  another row reads `failed`. One red run places a manifest without such a row:
  the placing itself turns it red, when the run's own pending file cannot be
  removed.
- **An early end places nothing.** A copy that ends before it has said that it
  finished places nothing, whatever its rows read, and the older manifest stays.
  Where every scenario had passed, every check of the runner's own had ended,
  nothing else had made the run red, and an exit with code 0 came before the
  manifest was placed, the run is red: `error[unplaced-manifest]`. With a check
  still to end it is `error[early-exit]`.
- **A named refusal withholds it.** After any [named refusal](#named-refusals)
  in the process but two, or a [fault of a file or of the
  folder](#faults-of-a-file-or-of-the-folder), no manifest of that process is
  placed, an older manifest stays, and the run prints no line about the
  manifest for it. The two: `unmet-scenario`, which is judged as any failed
  test is (the item above), and `manifest-placing-failed` where the manifest is
  in its place already.
- **A failed placing is red.** `error[manifest-placing-failed]`, with the
  reason the file system gave. It is one line and exit status 101, not a
  failing test. The same name is used, with other words, when the manifest is
  in its place and only the run's pending file could not be removed.
- **A folder of which this host can run no scenario, at least one of them
  unmet, places nothing.** The run is red (`error[all-unmet]`), and an older
  manifest stays.

## Host needs: a scenario this host cannot run

Some scenarios need something a host may lack: a sandbox, a second display, a
Windows file system. Declare the need once and tag the scenarios:

```gherkin
  @needs:sandbox
  Scenario: a job runs in a sandbox
```

```rust
Features::new("features")
    .feature("jobs", job_steps)
    .need(
        "sandbox",
        "These scenarios start a sandbox, and this host cannot make one.",
        || Command::new("bwrap").arg("--version").output().is_ok_and(|o| o.status.success()),
    )
    .manifest("features/run-manifest.ndjson")
    .run()
```

On a host whose check answers `false`, the scenario is not run and is
recorded in the manifest with the status **`unmet`**; its step code is kept.
Its test is listed as ignored, with the label `[unmet]` before its name. One
line at the end of the run names it:

```
gherkin-cargo-test: features/jobs.feature:7: unmet: "Jobs :: a job runs in a sandbox" was not run on this host. It needs sandbox: These scenarios start a sandbox, and this host cannot make one.
```

- **The tag** is `@needs:` and the need's name: lowercase letters, digits and
  hyphens, beginning with a letter. Several needs are several tags. It stands
  above a feature, a scenario or an outline, never on one row of an outline. A
  tag that looks like a need tag and is not one is refused
  (`error[near-miss-need-tag]`). A tag that names a need the call does not
  declare is refused (`error[undeclared-need]`).
- **The declaration** is `.need(name, explanation, check)`: the explanation is
  a sentence, printed beside each scenario this host cannot run; the check is a
  function that returns `bool`. Where a scenario of the folder is tagged with
  the need, or `.every_need_met()` is called, the check runs once for a run,
  before any scenario, also under `--list`; under cargo-nextest every test is a
  process of its own, and it runs once in each. It depends on the host only. A
  fault in a declaration is refused at the line that calls `.need()`. A check
  that panics has not answered (`error[undecided-need]`). A need that no
  scenario of the folder is tagged with is refused in a full run
  (`error[unused-need]`). A [full run](#the-run-manifest) is one with no name
  filter, no `--skip`, no `--ignored`, no `--list` and no `--bench`.
- **What a check must not do.** The runner guards against none of these but
  the last:
  - write to standard output, which `--list` reads: run a program with
    `output()`, not `status()`;
  - leave a process running: it holds the run's output open, and whatever
    reads that output waits for it;
  - change the working folder;
  - set a panic hook: it stays for the whole run;
  - set the variable `NEXTEST`: by it the runner knows cargo-nextest, and
    with it set a run under `--exact` that reached no scenario is green;
  - call the runner (a call of `run()` there is refused: `second-run`).
- **The step code stays owed.** Every sentence of an unmet scenario must have
  step code, and that step code counts as used.
- **`--ignored` and `--include-ignored` do not run an unmet scenario.** Its
  test fails there, so the run is red. Under `--ignored` it places no manifest,
  and under `--include-ignored` only where a row reads `failed`. The message
  names the scenario and each need that this host lacks:
  `features/jobs.feature:7: error[unmet-scenario]: "Jobs :: a job runs in a sandbox" was not run: it needs what this host lacks, and --ignored and --include-ignored do not change that. It needs sandbox: These scenarios start a sandbox, and this host cannot make one. Run it on a host that has it, or leave the flag out.`
- **`.every_need_met()`** declares that this host has every need (a CI host
  that must run everything): a check that answers `false` there is red
  (`error[host-lacks-need]`), and no scenario runs. A fault of a feature file
  or of a need tag is said instead: the run is then as for that fault alone,
  in which the scenarios of the sound files run.
- **Manifests can differ between hosts.** A host that lacks a need writes
  `unmet` where another writes `passed`. Commit the manifest of the host that
  runs the most. Readers of the manifest must know the status: use
  gherkin-trace 0.4.0 or later (0.3.0 reads `unmet` and not the need tags;
  older versions refuse a manifest that holds it).
- **A run in which this host can run no scenario** and lacks what at least one
  needs is red (`error[all-unmet]`), also where the others are parked (`@skip`,
  or unbound). So is a name filter or a `--skip` that reaches only unmet
  scenarios.

## N-version verification

Because the feature files are language-neutral and strictly separated from
step code, they support a workflow that used to be priced out of reach:
**independent implementations of the same spec, diffed against each other.**
Classic N-version programming meant paying two teams; with coding agents, a
second implementation of a pure kernel costs one prompt. The features are
the shared contract — this crate and its JS sibling
[gherkin-node-test](https://github.com/bingh0/gherkin-node-test) parse the
same dialect, so one `.feature` suite can drive both implementations
**verbatim**.

The mechanics, beyond running the same scenarios against both:

1. Drive both implementations with **identical generated inputs** — a
   deterministic PRNG implementable bit-for-bit in both languages (e.g.
   mulberry32: `wrapping_mul`/`^`/`>>` here ≡ `Math.imul`/`^`/`>>>` in JS),
   so both sides see the same doubles in the same order.
2. Compare a **checksum over every output** (not just pass/fail). Agreement
   to full float precision is the strongest correctness evidence available
   to someone who cannot read the code; disagreement localizes a bug to one
   side before any user ever sees it.
3. A behavioral divergence that **no scenario catches** is a spec gap with
   two witnesses — feed it back into the feature file.

When it's worth it: pure, deterministic kernels — parsers, numeric and
financial code, codecs, business rules — where subtle bugs (boundary
conditions, float behavior) would otherwise be silent; any port, where the
old implementation verifies the new one for free; anywhere the human
auditing the system reads only the features. When it isn't: I/O-heavy glue
and UI code, whose behavior *is* the environment rather than a function of
its inputs.

Proven in practice: a TypeScript signal-processing kernel and its
agent-written Rust port, bound to md5-identical feature files, matched to
six decimal places over thousands of PRNG-generated inputs — on the first
comparison.

This repo also eats its own cooking: `tools/parity` applies exactly this
discipline to the parser itself, diffing this crate against the JS sibling
over a shared corpus plus seeded fuzzing (canonical AST and lint-finding
dumps, compared byte-for-byte). It caught a real divergence no hand-written
test had — Rust's Unicode case folding matching the Kelvin sign `K` as `k`
where JS refuses — before any user did.

## Strictness surfaces feature-file bugs

The checksum workflow above is scoped to pure kernels. The *parser's*
strictness, though, pays off well outside that scope — including the I/O-heavy
CLIs the diff isn't aimed at. A worked example: an agent-driven port of a
stateful file tool — a folder organizer with moves, collision renames, undo,
and exit codes — re-driven through the same feature files.

The forensic detail is the sell. On first parse, `collisions.feature` was
**rejected at line 2**: its `Feature:` narrative began "When a file being
moved…", and the micro-grammar reads `When ` as a step keyword appearing before
any Scenario. pytest-bdd had run that same file green for the life of the
project. Porting the corpus also surfaced five real behaviors that no scenario
documented (trailing-dot classification, symlink skip, non-regular-file skip,
`--version`, corrupt-manifest undo) — so the contract came out **stronger than
the suite it was ported from**. The Python original and the Rust port then produced
byte-identical reports *and* filesystem trees across organize / dry-run / undo /
recursive / collisions.

The strict, simple parser doesn't just refuse bad input — it drives you to
better feature files.

## Supported grammar

| Construct | Notes |
|---|---|
| `Feature:` | exactly one per file, required |
| `Background:` | optional, at most one, must precede every `Scenario` |
| `Scenario:` | free-text title |
| `Scenario Outline:` | requires exactly one `Examples:` table |
| `Examples:` | a header row then ≥1 data row, `\|`-delimited |
| `<placeholder>` | substituted from the Examples columns — in step text **and** step data tables; every `<name>` must match a column |
| Steps | `Given` `When` `Then` `And` `But` `*`, followed by step text |
| Step data tables | `\|` rows after a step attach to it; the step closure receives an **`Option<&DataTable>`** as its last argument |
| Tags | `@skip` → trial ignored (steps must still bind); `@todo` → inverted: runs, expected to fail (failure printed, gates nothing) — a *passing* @todo fails the run naming the stale tag; `@only` → **rejected loudly** (use `cargo test -- '<filter>'`); the three are **mutually exclusive — combining them is a parse error**; `@needs:<name>` → the scenario needs something of the host ([host needs](#host-needs-a-scenario-this-host-cannot-run)), and combines with the other three; tags on `Feature:` apply to all its scenarios; any other tag is carried on `scenario.tags` with no runtime effect. A tag line holds only tags, each with its own `@`: a word with no `@` refuses the file, in every project, and from a word that begins with `#` the line is a comment (`@needs:x # note`) |
| `# comment` | a line that begins with `#` is ignored; on a tag line, so is everything from the first word that begins with `#`. A `#` inside a tag (`@a#b`) is part of the tag, and after a step or a title it is part of the text |
| Feature narrative | the `As a… / I want… / So that…` prose block is ignored |

Table cells honor the Gherkin escapes `\|` (literal pipe), `\\` (literal
backslash) and `\n` (newline); a backslash before any other character is
literal, so cells like `C:\Temp` need no escaping.

### Scenario Outline: one scenario, many values

When the same behavior should hold across a spread of inputs — the usual
suspects plus the extremes — write it once as a `Scenario Outline` and put the
values in the `Examples` table:

```gherkin
Scenario Outline: the counter reflects adding <amount>
  Given a counter at 0
  When I add <amount>
  Then the counter is <amount>

  Examples:
    | amount           |
    | 5                |
    | -3               |
    | 0.5              |
    | 9007199254740991 |
```

Each row expands into its own independent trial — fresh `World`, `Background`
re-run — named with the substituted title and a row suffix:
`Counter :: the counter reflects adding -3 [2]`. Placeholders substitute in
step text **and** step data tables; a `<name>` with no matching column is a
parse error, not a silent leak into the step text.

One honest caveat: expansion is text substitution, and in Rust a value passes
**two** gates — the step's regex decides what *binds*, and the step body's
`parse` decides what *survives*. The quick-start steps match `(\d+)` and parse
into an `i64`, so the `-3` and `0.5` rows won't bind until you widen the regex
to something like `(-?\d+(?:\.\d+)?)` — and the fractional row additionally
needs the parse (and the `World` field) to move to `f64`. Forgetting the regex
isn't a quiet pass: the unbound-step guard fails loudly and hands you the stub
for the exact expanded text. And an outline with a single `Examples` row gets
a [lint warning](#the-linter-role--under-someone-elses-runner) — that's a
plain `Scenario` with extra ceremony, and usually a missing case.

### Step matching and `DataTable`

Steps are matched by **regex source string** (`define`) or **exact literal**
(`define_exact`) — capture groups become the step's `args: &[String]`; parse
them in the step. There are no Cucumber Expressions (`{int}`, `{string}`);
write a regex. A regex must match the whole sentence: it starts with `^` and
ends with `$`, or it is refused where it is defined (see
[Whole-sentence patterns](#whole-sentence-patterns)).

A step with a data table receives `Some(&DataTable)` as its last argument,
API-compatible with cucumber so step code (and muscle memory) ports both ways:

```gherkin
Given these users
  | name | role  |
  | ada  | admin |
```

```rust
reg.define_exact("these users", |ctx, _, table| {
    let t = table.expect("step has a data table");
    t.raw();       // Vec<Vec<String>>, every row
    t.rows();      // rows minus the header
    t.hashes();    // Vec<HashMap>: [{name: "ada", role: "admin"}]
    t.rows_hash(); // two-column table → key → value map (panics otherwise)
    t.transpose(); // columns become rows → new DataTable
});
```

### Scenario-scoped cleanup: `ctx.defer(f)`

Cleanup runs after the scenario in reverse (LIFO) order — **including when a
step panicked**. The step failure, if any, outranks cleanup errors; if the
steps passed, the first cleanup error fails the scenario.

```rust
reg.define_exact("a scratch dir", |ctx, _, _| {
    let dir = mkdtemp();
    ctx.world.dir = Some(dir.clone());
    ctx.defer(move |_| { let _ = std::fs::remove_dir_all(&dir); });
});
```

## Deliberately unsupported — and rejected loudly

The design rule: **parse the supported subset correctly; reject the constructs
below with a `file:line` error.** A line that is none of them reads as narrative
(see the end of this section). Each of these is a `GherkinSyntaxError` with a
line number (for a fault inside an outline's expansion, the line of its
`Scenario Outline:`):

| Rejected | Why it's rejected, not ignored |
|---|---|
| Doc strings (`"""` / ` ``` `) | would be mis-read line-by-line as steps |
| Multiple `Examples:` per Outline | the 2nd header row would corrupt the expansion |
| `Examples:` with no data rows / no header | would expand to zero (vacuous) scenarios |
| Ragged table rows (Examples **or** step tables) | column misalignment would pass silently |
| A table row missing its closing `\|` | the trailing cell would be silently dropped |
| A table row with no preceding step | the data would silently belong to nothing |
| Unknown `<placeholder>` | almost always a typo; would leak `<name>` into a step |
| A `Scenario`/`Scenario Outline` with no steps | would run zero assertions and pass vacuously |
| A `Feature:` with no scenarios | a header plus narrative registers nothing and reads as a passing file — the same vacuous pass, one level up. When a construct near miss emptied the file (`scenario: s`), the error names that line |
| A step *after* its `Examples:` table | malformed ordering; the step would mis-attach |
| Tags before a `Background:`, an `Examples:`, a step or a table row, or at the end of the file | a mis-placed `@skip` would silently not skip. A blank line, a comment or a line of prose after the tags is let through: they apply to the next `Feature:`, `Scenario:` or `Scenario Outline:` |
| A word with no `@` on a tag line, before any `#` (`@smoke review`, or a line of prose that begins `@skip`) | the words of a sentence would be read as tags, and one that begins `@skip` would park a scenario nobody meant to park |
| A near-miss semantic tag (`@Skip`, `@SKIP`, `@Only`, …) | would be silently inert |
| Combined semantic tags (`@skip @todo` on one scenario) | every runner resolves the combination differently (this one would let `@skip` win silently); dialect parity with gherkin-node-test, which rejects these identically |
| `Rule:` (Gherkin 6) | grouping would be silently flattened |
| A step before any `Scenario`/`Background` | would be silently discarded |
| A 2nd `Feature:` / `Background:`, or `Background:` after a `Scenario` | ambiguous scope |

Two non-features by design, with no dedicated error: **Cucumber Expressions**
(write a regex) and **i18n** (English keywords only). A line that begins with a
non-English or wrong-case keyword (`then the total is 5`, `scenario: b`) reads
as narrative and is dropped with no error: a scenario that keeps another step
can pass without it. Only a scenario left with no step is refused.
`gct-lint --strict` finds such lines (`near-miss-keyword`, `dropped-prose`).

Two more faults pass with no error in 0.13.0 and are left for 0.14: a tag the
runner does not know is carried and does nothing, a misspelt `@skipp` too; and
a scenario written above the `Feature:` line is read as one of the file's.

## Named refusals

Every refusal added in 0.13.0 carries a short fixed name and, where it has
one, its place. The one exception is a
[word on a tag line that is not a tag](#supported-grammar): the parser refuses
it with a plain parse error.

```
<place>: error[<name>]: <message>
```

The place is the feature file and line when the fault is in a feature file
(`not-utf8`: the line of the first bad byte), and the file and line of the code
when it is in step code, a declaration or a second call of `run()`. Its path is relative to the working
folder (under cargo, the package folder), with `/` on every system. The panic's
own header above a refusal in code names the same file as the compiler was
given it (relative to the workspace root, with `\` on Windows): take the place
from the refusal's own line. Where the runner cannot find the line of the code
it says so ("The place of this ... could not be found.") and names no file. Two
refusals are about a file of the manifest, and their place is that file's path
with no line: `foreign-pending-file` (the pending file) and
`manifest-placing-failed` (the manifest). Seven have no place, and begin with
`error[<name>]`: `all-unmet`, `early-exit`, `copy-stopped`, `copy-end-unknown`,
`copy-report-failed`, `copy-start-failed` and `unplaced-manifest`. The message
says what to do. A refusal that the runner prints itself, outside a failing
test, begins with `gherkin-cargo-test: `.

A tool recognises a refusal by the pattern `error\[[a-z][a-z0-9-]*\]`, never
by the words of the message. A name once published does not change. Refusals
that existed in 0.12.0 have no name and keep their words, but for the end of one
filter line, which now reads "no scenario ran".

Under `run()` every named refusal turns the run red, with exit status 101
(`copy-stopped`, and `copy-report-failed` where the first process cannot read
the report, keep the copy's own code when that is not 0). The one
exception is `all-unmet` under `--list`, and under `--bench` with no name
filter and no `--skip` (the last item below). How it arrives depends on where
the fault is:

- **In step code or a declaration** (`whole-sentence`, `invalid-need-name`,
  `unexplained-need`, `duplicate-need`): a panic at that line. The test target
  stops before any scenario.
- **In one feature file** (`invisible-character`, `not-utf8`,
  `near-miss-need-tag`): the check `<file> :: parses` fails. Nothing of that
  file runs; the other files run.
- **In the folder as a whole**: one failing test named `refused: <name>`.
  For `duplicate-feature-name`, `duplicate-test-name`, `undecided-need`,
  `host-lacks-need` and `foreign-pending-file` it is the only test, and no
  scenario runs (`host-lacks-need` gives way to a fault of a feature file or of
  a need tag, which is said instead). For `undeclared-need`, `unused-need` and
  `all-unmet` the other tests run beside it. A scenario whose tag names an
  undeclared need is not run and fails too, under `undeclared-need` at its own
  place. `unmet-scenario` is the failure of the scenario's own test, at the
  scenario's place; the other tests run.
- **In how the run ended**: a line of the runner's own and no failing test.
  `early-exit`, `copy-stopped`, `unplaced-manifest` and `second-run` come at
  the end, from the supervising process. `manifest-placing-failed` comes at the end from
  either process, and so does `foreign-pending-file` when the file appeared
  during the run. `copy-start-failed` comes in place of the run, from either
  process; `copy-stopped` lines follow it when the copy cannot take the run's
  file, or when each copy started another. `copy-end-unknown` comes at the end,
  from the supervising process. `copy-report-failed` comes from the copy, when it
  cannot write to the run's file (a full disk, for one): a line of the runner's
  own, said once, with which the copy ends at that moment, and then
  `copy-stopped`. The run is red also where another thread was already ending
  the copy with code 0. Where something holds the copy back for 5 seconds (a
  thread that keeps the lock of standard error, a destructor that waits for a
  thread or that takes that long), the copy is aborted: `copy-stopped` names
  that end (on Windows the exit status is then the abort's code), and the line
  of `copy-report-failed` may be missing. The cases in which this does not
  hold are under [Known limits](#known-limits). The supervising process says
  `copy-report-failed` too, at the end, when it cannot read the run's file.
- **Under a selection that leaves the failing test out** (a name filter,
  `--skip`, `--exact`, `--ignored`, `--list`) or under `--bench`, which runs
  no test: the refusal is printed once at the end of the run, and the exit
  status is 101. Three refusals depend on the selection. `unused-need` is judged
  in a full run only (one with no name filter, `--skip`, `--ignored`, `--list`
  or `--bench`). `unmet-scenario` arises only under `--ignored` and
  `--include-ignored`. `all-unmet` is not said under `--list`, nor under
  `--bench` with no name filter and no `--skip`: they run nothing and end with
  exit status 0 over it. Nor is it said under `--ignored` and
  `--include-ignored` where the tests of the unmet scenarios fail themselves.

| Name | What triggers it | The fix |
|---|---|---|
| `whole-sentence` | a pattern given to `define` that does not start with `^` and end with `$`, has a bar outside every group, or has the multi-line flag | write the pattern as the message shows |
| `invisible-character` | a feature file holds a character a reader cannot see for what it is | remove or replace it; build it in step code where a scenario is about it |
| `not-utf8` | a feature file holds bytes that are not valid UTF-8 | save the file as UTF-8 |
| `duplicate-feature-name` | two feature files of one folder declare one feature name | give each file a name of its own |
| `duplicate-test-name` | two scenarios of one folder would get one test name, also where the label of one makes it (`[skip] Pay` beside `Pay`) | rename one; keep ` :: ` out of names and titles |
| `undeclared-need` | a tag `@needs:<name>` names a need the call does not declare | declare it with `.need(...)`, or remove the tag |
| `unused-need` | a declared need that no scenario of the folder is tagged with (judged in a full run) | remove the declaration, or tag the scenarios |
| `unexplained-need` | the explanation of a need is empty or one word | explain it in a sentence |
| `undecided-need` | the check of a need panicked | make the check answer `true` or `false`, at once |
| `duplicate-need` | a need is declared a second time | keep one declaration |
| `invalid-need-name` | a need's name that a tag cannot spell | use lowercase letters, digits and hyphens, beginning with a letter |
| `near-miss-need-tag` | a word on a tag line looks like a need tag and is not one (`@need:sandbox`, `@needs`, `needs:sandbox`) | write `@needs:` and the name; put each tag after its own `@` |
| `host-lacks-need` | `.every_need_met()` was called and a check answered `false` | give the host what it lacks, or remove the call |
| `all-unmet` | no scenario of the folder can run and at least one needs what this host lacks, or every scenario a selection reached does | run on a host that has the need, or choose other scenarios |
| `early-exit` | the process ended with code 0 while a scenario was running, after one failed, after a check of the runner's own failed, before every scenario had run, or before every check of the runner's own had run, also where a manifest was asked for | remove the exit call or, where a scenario was running, let the step panic |
| `copy-stopped` | the process that runs the scenarios ended before it finished: another exit code, a signal, an exit with 0 in a run that was red already (after a named refusal that no check has shown, for example), before its tests were counted or when no scenario was to run and no check of the runner's own was left to run | find what ended it; the output above may show it |
| `copy-start-failed` | the second process could not start the run: it reached `run()` in another working folder than the first, was about to run something else (the feature files, the manifest's place or the names given), cannot read its working folder, or cannot take the run's file; the temporary folder is inside the project or cannot be written, `GCT_SUPERVISED_RUN` was removed, too many runs started at once, or runs started each other more than 8 deep | fix the cause the message names |
| `copy-end-unknown` | the second process ran, and the system does not say how it ended | on Unix, do not start the test binary with the signal SIGCHLD ignored, and let no code in `main` wait for a process it did not start |
| `copy-report-failed` | the second process cannot write its report to the run's file in the system's temporary folder, or the first process cannot read that report | make sure that the processes can write and read there; a full disk or a limit on file size prevents writing |
| `unmet-scenario` | `--ignored` or `--include-ignored` started a scenario that needs what this host lacks; it fails, and nothing of it ran | run it on a host that has the need, or leave the flag out |
| `unplaced-manifest` | every scenario that was to run passed, every check of the runner's own that was to run had ended, the run [owed a manifest](#a-supervised-run), and it ended before the manifest was placed: only the placing was left | let the process end by itself after the last scenario |
| `manifest-placing-failed` | the finished manifest could not be moved into its place, or it is in its place and the run's pending file could not be removed | make the manifest's path a file in a folder that exists and can be written; in the second case remove the file the line names |
| `foreign-pending-file` | a file named `<manifest>.pending` that the runner did not write | move or remove it |
| `second-run` | `run()` was called a second time in one process | call `run()` once, as the last act of `main`; give each feature folder a test target of its own |

The full message of each is in the [release notes of
0.13.0](https://github.com/bingh0/gherkin-cargo-test/blob/v0.13.0-rc.1/docs/release-notes-0.13.0.md#every-new-refusal-its-message-and-its-fix).

### Faults of a file or of the folder

A feature file that does not parse or cannot be read, and a feature folder
that is missing, empty, unreadable or not a folder, are not named refusals:
their words are older and they have no name. They are red in the same way,
under every selection, `--list` included. The fault fails the check
`<file> :: parses`, or the one test about the folder; where a selection leaves
that test out, or under `--bench`, the fault is printed once at the end of the
run and the exit status is 101. A run in which a step, a definer or a thread
ends the process early is red and says that, and may not say the fault. No
manifest is placed. Mend the file or the path.

### Whole-sentence patterns

A pattern given to `define` is checked when it is defined. It must start with
`^` and end with `$`, so that it matches a whole sentence and never a part of
one. A flag group goes after the `^`: `^(?i)the counter is (\d+)$`. A string
given to `define_exact` is accepted as it is.

```
tests/features.rs:12: error[whole-sentence]: the pattern a counter at (\d+) is not written in the whole-sentence form: it does not start with ^ and it does not end with $. Write it as ^a counter at (\d+)$. The pattern may still be correct; it is refused because the check reads how a pattern is written, never what it means.
```

- The pattern and the form are shown as the value of the string, line breaks
  included (then only the first line carries the place and the name). Write the
  form in a raw string (`r"..."`), or write each backslash twice.
- A correct pattern written another way (two anchored alternatives joined by a
  bar, anchors inside a group) is refused; the message says it may still be
  correct. Every form a refusal shows is itself accepted.
- The multi-line flag is refused in every spelling (`(?m)`, `(?m:...)`,
  `(?im)`): under it `^` and `$` match at a line's edge, not the sentence's.
- An invalid pattern keeps its 0.12.0 message ("invalid step pattern") and has
  no name.

### Refused characters and files that are not UTF-8

A feature file read by `Features`, by `parse_feature` or by `lint_feature` is
refused when it holds one of 236 characters: bidirectional controls,
zero-width and invisible characters, the tag characters, the space
look-alikes (the no-break space and the other Unicode spaces, the line and
paragraph separators, the Hangul fillers, the Braille blank, the Mongolian
vowel separator), the Mongolian selectors `U+180B` to `U+180D` and `U+180F`,
every control character except the tab, the line feed and a carriage return
directly before a line feed, and the format characters that are not shown. The
variation selectors `U+FE00` to `U+FE0F` and `U+E0100` to `U+E01EF` are not
refused. A flag emoji built from tag characters, and an emoji built with a
zero-width joiner, are refused. A single leading byte-order mark is skipped.

- The column counts from 1 in Unicode characters; a skipped byte-order mark
  still takes column 1 of line 1; a tab is one column. An editor that counts
  another way differs after an emoji, a combining accent or wide text.
- A file whose bytes are not well-formed UTF-8 is `not-utf8`, naming the first
  bad byte and its line (counted in line feed bytes); no byte is read as a
  replacement character. A valid file that holds `U+FFFD` is accepted. A
  UTF-16 or UTF-32 file with no mark and only ASCII letters is refused as
  `U+0000`.
- `parse_feature` and `lint_feature` take text, not bytes, so they cannot see
  bytes that are not UTF-8. `decode_feature(bytes, filename)` turns a file's
  bytes into text, or into the `not-utf8` refusal; `Features` and `gct-lint`
  read every file through it. `execute_steps` takes steps already parsed and
  scans nothing. The list does not follow later versions of Unicode.

### Feature names and test names

Two feature files of one folder with one feature name are refused, naming
both files and lines; two scenarios of different files with one test name
likewise. A test name includes its label, so a feature named `[skip] Pay` with
a scenario `refund` is refused beside a feature `Pay` with a scenario
`refund`, under each of the labels `[unbound]`, `[unmet]`, `[skip]` and
`[todo]`, on every host. The whole folder is refused: no scenario of it runs. Names are
compared as written: names that differ only in letter case are two names, and
look-alike spellings and doubled spaces pass. With three files declaring one
name, the refusal names the first two; files are ordered by the code points
of their paths. A row of an outline is compared by its full name, with its
`[n]`. Two scenarios of one file with one title keep their 0.12.0 check and
its words.

## Known limits

Every limit of the runner that is known, in one place. Each is something the
runner does not see, does not check, or has not been proved to do.

**Where the guard ends.** The runner guards against accident and against the
cheap shortcut to a green result. It does not guard against code written to
deceive it: the code under test runs with the runner's own powers. 0.13.0
adds nothing against deliberate deception.

**Threads.**

- A panic on a thread that no step joined is not seen. The scenario is green
  and its manifest row says `passed`. Start such work with
  `std::thread::scope`, or join the thread and unwrap its result.
- A thread that is still running when the last scenario ends is not seen. The
  run is green.
- Both could be detected, but only with false reds, so the runner does not.
  A panic hook also sees the panics of green scenarios: an expected panic on a
  thread that the step joins, and a thread that catches its own panic. A hook
  is lost when the project installs its own. The standard library cannot list
  the threads that are alive, and a thread that waits for connections until
  the process ends is ordinary in a test harness: a rule against live threads
  would turn such a suite red on every run.

**An early end** (see [A supervised run](#a-supervised-run)).

- Nothing watches the supervising process. The code before `run()` runs in it
  too: a thread or a handler it leaves behind that ends the process with code 0
  ends the run green, and the copy is not judged. The copy goes on, so a red
  report can stand under a green status.

- Code that ends the process with code 0 after every scenario and every check
  of the runner's own had passed, with no refusal and no fault of a file or of
  the folder on record, still wins: the run is green, unless it owed a
  manifest or no scenario was to run.
- On more than one thread a check of the runner's own can still be running
  when the last scenario passes. The same exit with code 0 is then red in one
  run (`early-exit`) and green in the next. With `--test-threads 1` the checks
  of a feature file end before its scenarios start.
- A scenario that `early-exit` names as running was running when the process
  ended. It may not be the one that started the work.
- An early end is seen by `run()` only, not by the functions below `Features`.
- When something ends the copy before the harness prints its failures, the
  text of a failure or of a refusal is not printed. A refusal or a fault that
  only the end of the run would have said is then named nowhere, also where the
  line of the early end names a failed check. The run is red.
- The lines about scenarios this host cannot run are printed at the end of the
  run. A run that ends early prints none.
- A run whose copy cannot write its report ends at that moment: the clean-up of
  the scenarios still running does not run, and a process that one of them
  started is left running.
- The abort that ends a held copy after a lost report needs a thread. Where
  none can be started (a starved system), a held lock of standard error, or a
  destructor that waits, hangs the run.
- A green run cannot be ruled out in one moment. An exit that comes between
  the report that could not be written and the emptying of the run's file, two
  neighbouring statements, ends the copy with its own code, and the run is
  judged from the reports written before. Where that code is 0, every
  scenario and every check of the runner's own had been reported, and either
  the run owed no manifest or the second process had already said that it
  finished (its manifest is then placed), the run can be green over a refusal
  whose report was the lost one.
- Where the supervising process cannot read the run's file after the second
  process has ended, what that process did is not judged: the run is red
  (`copy-report-failed`, with the second process's code when that is not 0) and
  no manifest is placed, also where every scenario had passed. A second process
  that a signal stopped is `copy-stopped`, as ever.
- An interrupt or a kill that reaches both processes ends them with no line
  from the runner. The run is not green: the system records how the test
  process ended. A signal sent to the supervising process alone leaves the
  copy running to its end. Its manifest is not placed, and the summary it still
  prints is no verdict.
- A kill in the first milliseconds of a run leaves one small file of the
  runner in the temporary folder.
- 32 runs of one test binary with equal arguments, all still before their
  `run()`, refuse the next one (`copy-start-failed`). The message names
  both causes: a `main` that removes `GCT_SUPERVISED_RUN`, so that each copy
  starts another (stop removing it), and that many runs started at once (start
  fewer at once). A killed run counts for 10 seconds more.
- At most 8 supervised runs can be nested, each started by a step, or by the
  code before `run()`, of the one before. The next one is refused
  (`copy-start-failed`). In this case and the one above, the first
  `copy-start-failed` line in the output names the cause, except where `main`
  starts its own test binary (below).
- When another program renames the working folder while the second process
  starts, the run is refused (`copy-start-failed`) and the line blames `main`.
  Run it again.
- A `main` that starts its own test binary before `run()`, with the same
  arguments and with no variable under a new name, hands the run's file to the
  process that its second process starts. Where that process is in another
  working folder, or would run other feature files, another manifest's place or
  other names, it is refused (`copy-start-failed`, in the output of the process
  `main` started). If `main` then ends, the run is red; if it goes on to
  `run()`, the second process supervises another one, and the run is red, the
  manifest in its place possibly one that a later process placed. A `main` that
  does this in every process is red after 8 supervised runs. Where the started
  process would run the same and differs only in what its steps hold, its report
  is taken for the run's own: the run can be green although the steps of this
  run did not run. The remedy that the refusal names does not help here. Fix:
  give the command that starts the binary a variable under a new name
  (`.env("SUITE_STARTED", "1")`); the started run then supervises itself.
- A `main` that removes `GCT_SUPERVISED_RUN`, and also gives each process a new
  temporary folder or removes the runner's files from it, starts copies
  without end.
- `run()` ends the process, and a second call in one process is refused
  (`second-run`). A call that would have come after the first run ended is
  never made, and nothing says so: a loop that calls `run()` for each folder
  runs the first folder only. Call `run()` once, as the last act of `main`,
  and give each feature folder a test target of its own.
- A second call of `run()` from a thread is not heard, and the run ends as it
  would without it, when it comes after the copy has ended (also while the
  manifest is being placed), or when the first call ends the process at
  `--help`. Two versions of this crate in one test binary do not know of each
  other's `run()`. `run` taken as a function value does not give your line as
  the place.
- A second call of `run()` in the first process, from a thread that holds the
  lock of standard error, hangs the run: the call never returns, so the lock
  is never released, and the first process waits for it to print its line.
- The words of `early-exit` name a step also where a thread that outlived its
  step made the exit, while another scenario was running. They say "let the
  step fail" also where a step had failed and the exit came before the end of
  its scenario: from a panic hook of the project, or from the drop of the
  `World`.

**Refusals** (see [Named refusals](#named-refusals)).

- A refusal, and a
  [fault of a file or of the folder](#faults-of-a-file-or-of-the-folder), ends
  the test target with exit status 101 (`copy-stopped`, and `copy-report-failed`
  where the first process cannot read the report, keep the second process's own
  code when that is not 0) under every selection, `--list`
  included, so cargo-nextest cannot list a target that has one. `all-unmet`
  does not stop a listing, and `unused-need` is judged in a full run only.
- A name that begins with `.` is not left out: the lock link an editor keeps
  beside an unsaved file (`.#a.feature`) is read as a feature file that cannot
  be read, so every run of the folder is red until the editor removes it.
- The place of a refusal in step code is the line that called `define` or
  `.need`. A helper function of your own around the call is the place, unless
  the helper carries `#[track_caller]`.
- The runner looks for the source file under the working folder of that moment,
  then under each folder above it. So after a change of the working folder the
  place reads `../tests/steps.rs:6`, for example, or the refusal says that it
  could not be found; a `.need` written before the change is no exception
  where the run reports it later (`unused-need`, for example). A
  file of the same relative path that stands there in its place is named
  instead. The place is not found either when `--remap-path-prefix` changes the
  path that the compiler was given for the file.
- A refusal at a definition is printed by the panic hook, and once more by the
  runner as the last line, so a project hook that prints nothing does not hide
  it. Such a hook still hides an invalid pattern, a definer's own panic, and a
  refusal at a declaration (`.need`), which `main` raises before `run()`: the
  run ends with exit status 101 and no text. A refusal that a step raises and
  does not catch is printed twice, or once under such a hook, and once more
  where its scenario is `@todo`. In the first process, a panic inside `run()`
  (for one, an argument that is not Unicode) ends the run with exit status 101
  and, under such a hook, no text.
- A refusal that a step raises and catches (a registry built inside a step)
  ends `run()` with exit status 101. When no trial of that run failed, the
  runner says the refusal at the end, after "test result: ok", once. When a
  trial failed it adds no line: the text stands where the panic hook printed
  it, and under a project hook that prints nothing it is not printed at all.
- Refusals are recorded for the whole process. `run()` never returns, so a
  process has one manifest at most, and any refusal of the process but the two
  named under [When the manifest is
  placed](#when-the-manifest-is-placed-and-when-it-is-withheld) withholds it,
  one too that a step raised from a registry of its own and caught. There
  gherkin-node-test places the manifest (on Node, Deno and vitest without the
  reporter); both runs are red.
- With the compiler flag `-C panic=abort` (cargo ignores `panic = "abort"` in a
  profile for a test target), or during another panic, a refusal at a definition
  or a declaration aborts the process that raised it. For a definition that is
  the second process: the run is red, with a `copy-stopped` line that does not
  name the refusal; the refusal stands in the output above it. On Unix the abort
  is a signal: the line names it, and the exit status is still 101. On Windows
  it is a code: the line reads "ended with code", and the exit status is that
  code. For a declaration it is the first process, before `run()`: the target
  ends by the abort itself, with the refusal in its output and no line of the
  runner's own.
- A refusal raised by a thread that a definer or a step started and did not
  join can come after the runner looked. Before the process ends, it makes the
  run red, with exit status 101, after "test result: ok": the panic hook's
  print is its only text, no manifest is placed, and `<manifest>.pending` can
  stay. After the process has ended nothing was refused and the run is green.
  Join the thread.
- In a folder whose names collide, a refused feature file, or one that cannot
  be read or parsed, is not reported in that run: the folder's refusal is the
  only test.
- When a folder holds two faults of need tags, the folder's test and a file's
  test each say one. `unused-need` is also said beside `undeclared-need`.
  Refusals printed at the end of the run begin with the folder's, whatever the
  order of the files.

**The functions below `Features`.**

- `parse_feature` and `lint_feature` return the fault and record nothing. A
  caller that ignores the result is not stopped. They read one file, so they
  do not compare names, and they know no declared need.
- `StepRegistry` used alone accepts a definition after a lookup.
- `GherkinSyntaxError` carries the line of a fault and not its column.

**Feature files.**

- The line of `not-utf8` counts line feed bytes. In a file whose lines end
  with a bare carriage return the line shown is too low.
- A feature file that the project's own code rewrites while the tests are
  built (a definer can) is read in two states: its names and need tags are
  judged in the first, and its tests are built from the second. Names that
  collide only in the second are not refused, and a scenario that has its need
  tag only there can run on a host that lacks the need. A file that does not
  parse at first and parses at the second reading leaves `host-lacks-need` and
  `all-unmet` unsaid, so such a run can be green.
- A scenario whose test name equals the name of one of the runner's own
  checks (`<file> :: parses`, for example) is not refused: two tests then have
  one name.
- With Rust 1.100, and not with 1.85, a test name (the feature's name, ` :: `
  and the title) of more than 65,535 characters panics the harness where it
  prints a line for each test. The run is red, and the text does not name the
  scenario.
- A feature file whose name begins with a label (`[skip] b.feature`) is not
  refused. The test of the runner's own check of that file can share its name
  with a parked scenario of another feature, and under cargo-nextest such a
  check can then be left out.
- A feature file whose name is not valid Unicode is known by a changed name
  (each bad part reads `U+FFFD`), so a definer or a held entry meant for another
  file can take it, and the run passes. Refused from 0.14.

**Settings** (see [Waiting](#waiting)).

- The first process of a run reads the settings and refuses a bad one. The
  second reads them again only when a step asks. So a setting that is good in
  the first and bad in the second stops nothing unless a step asks: the run
  can be green. It takes a variable that is there already and that `main`
  gives another value in the second process, or a settings file that changes
  between the two.

**Host needs** (see [Host needs](#host-needs-a-scenario-this-host-cannot-run)).

- Two test targets, or two processes, that declare one need differently are
  not compared. Within one process, two `Features` that declare a need from
  one line with one explanation are read as one declaration. The runner cannot
  compare their checks, and it asks only those of the one `Features` that runs,
  so two different checks pass.
- A check has no time limit. A check that creates what it tests for answers
  yes.
- Only a [full run](#the-run-manifest) judges `unused-need`: not one with a name
  filter, `--skip`, `--ignored`, `--list` or `--bench`. A selected run names no
  unmet scenario that the selection left out.
- `--ignored` alone on a folder with no ignored scenario runs nothing, and
  `--bench` alone runs no test. Each is green unless a refusal or a fault of a
  file or of the folder is on record; `--bench` also for a folder whose
  scenarios are all unmet.
- Under cargo-nextest `unused-need` is never judged, and the line of an unmet
  scenario is not printed: nextest shows the test as skipped.

**The manifest** (see
[When the manifest is placed](#when-the-manifest-is-placed-and-when-it-is-withheld)).

- A relative manifest path and a relative feature folder are resolved once,
  when `run()` builds its trials: a definer or a step that changes the working
  folder changes neither the rows nor the manifest's place. A `main` that changes the
  working folder before `run()` changes both, and it must reach the same folder
  in both processes ([A supervised run](#a-supervised-run)).
- A value that `main` takes from the working folder before it moves, and
  holds for its steps (a program's path, a settings file, the path it puts into
  `ABDD_MACHINE_ENV`), is taken from the new folder in the second process. The
  two processes compare what they run and not what a step holds, so nothing is
  refused, and the steps can test another program than the one `main` meant.
  So is a value that a need's check reads: the check runs in the second process
  only. Take such a value from `env!("CARGO_MANIFEST_DIR")`.
- The two processes do not compare the place of the feature folder: another
  folder with the same files is run in its stead, and the manifest's rows name
  that folder ([A supervised run](#a-supervised-run)).
- On Windows, a feature folder on another drive than the manifest leaves its
  whole path in the rows ([The run manifest](#the-run-manifest)).
- A feature folder given by a link that stands outside the project and leads
  into it keeps the link's name in places and rows
  (`../../outside/link/a.feature`).
- Two runs that place one manifest at the same time are both green. The
  manifest is that of the run that placed last. They share one
  `<manifest>.pending`, so the record of a run that was killed can be lost. On
  Windows, where a file that another program holds open without letting others
  remove it cannot be replaced, a run tries again, each time it meets one, for
  about 2 seconds; a file that stays open longer makes it red
  (`manifest-placing-failed`). A leftover `<manifest>.pending.<id>` of a killed
  run that is not yet more than 60 seconds old stays until a later run; one
  that Windows never lets a run remove stays, and no run names it: delete it by
  hand. A run whose own such file reads as older than that to another run (it
  was held between writing and renaming it, on a suspended machine for example,
  or the clock of a shared folder's server is that far from this host's) can
  have it cleared, and ends red (`manifest-placing-failed`). Run it again:
  nothing is wrong with the manifest's path, although the line speaks of it.
- A World whose `drop` panics after the steps passed fails the scenario's test,
  and the scenario's row still reads `passed`. Where another row reads
  `failed`, the manifest is placed with both rows.
- A World whose `default` panics leaves its scenario with no row, and the
  manifest is withheld with no line that says so ([When the manifest is
  placed](#when-the-manifest-is-placed-and-when-it-is-withheld)).
- With `NEXTEST` or `NEXTEST_EXECUTION_MODE` set, a file of another program
  under `<manifest>.pending` is not refused (`foreign-pending-file`): the file
  is not touched, the scenarios run and no manifest is written. So
  cargo-nextest's run of one scenario is green over it. `--exact` is not
  needed for this; a wider run is red by the manifest's own test
  ([The run manifest](#the-run-manifest)), where the selection lets it run.
- A runner that starts a process for each test and sets none of cargo-nextest's
  variables is not recognised: a manifest asked for is then never written, and
  nothing says so ([The run manifest](#the-run-manifest)).
- A lane that always passes a name filter or `--skip` never refreshes the
  manifest, and no line says so.
- An older manifest that a red run left in place can read `passed` in every
  row: the file does not say that the latest run was red.
- No mark in the manifest says that the test binary was built with the feature
  [`__unsupervised`](#the-feature-__unsupervised). Cargo joins
  the features of a workspace, so one member's choice of it reaches the others.
- A manifest row can name a file that is not there, where a folder on the way
  to the feature file has a name that is not Unicode.
- A `main` that returns before it calls `run()`, or that builds its `Features`
  and forgets `.run()`, is green, with no manifest. An older manifest stays as
  it was; only the missing test output shows it. Written `fn main() -> !`, as
  in the [quick start](#quick-start), a `main` that returns early, or that
  forgets `.run()`, does not compile. It still compiles, and can be green, where
  `main` ends the process itself (`std::process::exit(0)`), also after it built
  a `Features` that it never ran.
- A test target without `harness = false` never calls the runner: cargo's own
  harness runs, says `running 0 tests` and is green. The `#[test]` of the
  [quick start](#quick-start) fails there. It protects only a file that carries
  it, and a name filter can leave it out.

**Not yet true in 0.13.0.** Both runners follow one rule. A clean run is a run
of feature files that pass the strict lint, apart from what the project has
allowed, in which at least one scenario was to run, every scenario that was to
run has run and passed, every check of the runner's own that the selection lets
run has passed, and the runner has refused nothing. A complete run is a clean
run in which every scenario ran. A run that is not complete says so and says
why, and nothing is passed over, or run as something else, in silence. 0.13.0
does not yet meet the rule in these points; a point leaves the list when a
release closes it.

- The runner does not run the linter, and does not say that nobody did. Gate on
  it with [a guard test](#a-guard-test-to-paste).
- A run in which nothing ran, because every scenario of the folder is `@skip`
  or held by `.wip` or `.wip_scenarios`, is green. Its manifest is placed, and
  no line says that nothing ran. It is red from 0.14.
- Only an unmet scenario gets a line of the runner's own that says why it did
  not run. A `@skip` or an unbound one has its label in cargo's list and no
  more.
- A run under a name filter or `--skip` does not say that it was a selected one.
- A scenario with a sentence that has no step code, and that no register
  holds, turns a whole run red by the check `step definitions are complete and
  unambiguous`. A selection can leave that check out (`--skip "step
  definitions"`, or a name filter that does not reach the check, such as the
  feature's title): the scenario is then ignored or left out, and the run is
  green if at least one scenario ran and what ran passed.
- The line of an early exit names none of the scenarios that the run never
  reached. Where a feature file is broken, no line says that the scenarios of
  the other files ran.
- The parser passes over a keyword that is nearly right: under `scenario:` in
  lower case the steps run as part of the scenario before it, and a step that
  begins `then` in lower case is dropped. The
  [linter](#the-linter-role--under-someone-elses-runner) warns about both. A
  tag that the runner does not know does nothing. A `Scenario:` above
  `Feature:` is read and run, without the tags of the `Feature:`.
- Under a panic hook of the project that prints nothing, some red runs end with
  no text (Refusals, above).
- Two runs cannot be seen at all: a `main` that returns before `run()`, and a
  test target without `harness = false` (The manifest, above).

**Not run.** On Windows and on macOS 0.13.0 has run only in this repository's
CI (every test target, and the targets that start processes or race ten times
each), never in another project. On Windows that includes a feature folder and
a manifest given in the verbatim form (`\\?\C:\...`), relative to a drive
(`C:folder`) or by a short (8.3) name, and a run with relative paths from a
mapped drive or a network share. Two forms have not run: a path with a root and
no drive (`\folder`), and a folder on a share given by its path on the drive. By
reading, a message can show their place by a longer way than needed, and the
manifest's rows are right. A killed process there has a code, 1, and no signal:
a killed copy ends the run with exit status 1, and its line reads "ended with
code 1".
cargo-nextest was not installed where this release was built: its case was
imitated by setting its variable and passing `--exact`.

## Deviations from gherkin-node-test

Same grammar, same guards. Most differences are where Rust is genuinely
different, and those are deliberate.

| Node | Rust | Why |
|---|---|---|
| opt-in typed world since 0.10.0 (`StepRegistry<W>`, type-level: the world is still born `{}`, its shape accreted by steps) | **typed `World` per feature** (`StepRegistry<W>`, `W::default()` per scenario) | the deviation narrowed at 0.10.0: node types the world too, checked only by the consumer's own tsc. What remains deliberate is construction and enforcement — Rust builds `W::default()` per scenario and the compiler enforces the shape at build |
| `@todo` → plain test, inverted (xfail) | same inversion, with a `[todo]` trial kind label | since 0.9.0 the siblings share the inversion (runs everywhere; failure printed, gates nothing; a *passing* @todo is red naming the stale tag). The label is the one ratified asymmetry: libtest-mimic supports kind markers, the JS runtimes have none for plain tests |
| invoke-time **args-consumption guard**: the callback signature must declare exactly what the sentence produces (captures + table), defaults refused, rest-form exempt | **no arity guard**: a closure always takes the context, `args` and `Option<&DataTable>`, so it cannot declare more or fewer parameters than the sentence produces. It can still ignore them: `\|_, _, _\| {}` is green on a step with captures and a table, and neither rustc nor clippy warns | the arity half is unrepresentable in Rust; the consumption half is open |
| `lintStepDefinitionSource` — step-source lint (unearned-absence on literal-needle negations, rest-signature sightings, statement-attached sanction markers with stale-sighting) | **no lint — but not because the class is unrepresentable**: the shipped forms are JavaScript assertion dialects, and Rust closes two species by construction (`Option` must be handled; worlds are typed structs). A reader that falls back to a default (`unwrap_or_default()`, `unwrap_or("")`) reopens the first: a missing key reads `""`, and every `!=` against it passes. And `assert!(!out.contains("wrong needle"))` rots in Rust exactly as in JS; clippy does not sight needles | Left for 0.14, where a step lint is to be built; re-measured 2026-11-07 when its revisit condition (errata 2026-08-25: a Rust step corpus that accumulates absence assertions) was met. Two in-house Rust corpora (884 definitions) give 27 literal-needle default fires (3.2% and 2.8%), or 45 counting a project `assert_lacks(text, "needle", …)` helper, which a port would see only through node's `config.rules`. One fire found a needle with no source and no positive control, an external UI string, but on a redundant `Then`. Its load-bearing copy sat in a readiness predicate (`if … && !text.contains("…")`) that an assertion-dialect rule cannot see. The other silent absences found by reading had earned needles: a `!= "host"` over an inspect reader that defaults to `""`, a negated event that cannot occur, a name prefix no step ever observes. A substring earnedness test clears all three. What they lack is a positive control: a check that the thing can appear. No text rule sees that, so the doctrine is language-neutral and lives in the node sibling's [assertion asymmetry](https://github.com/bingh0/gherkin-node-test/blob/main/docs/workflow.md#the-assertion-asymmetry), not in a lint. A Rust default rule still has no data to earn admission |
| unbound scenario → node:test TODO | unbound scenario → **ignored trial** (kind `unbound`) whose body **fails with its reason** | same visibility, same ratchet: the binding guard fails the suite unless `.wip()`, in each runner's own words; and `cargo test -- --include-ignored` can't turn parked debt into a vacuous pass |
| zero dependencies | **two boring dependencies** (`regex`, `libtest-mimic`) | hand-rolling a regex engine or a test harness protocol would be its own foot-gun; zero-dep is a non-goal here |
| throws on parse error at load, and a named refusal of a feature file stops the load | a parse error, and a named refusal of one feature file, becomes a **failing trial** (`base :: parses`); nothing of that file runs | sibling features still report; the suite is red either way |
| lint findings carry plain strings (`rule`, `severity`); `filename` defaults to `<feature>` | **`LintRule` / `LintSeverity` enums** with `as_str()`; `filename` is explicit | the compiler exhaustiveness-checks rule matches that JS can't; the *string forms and finding text* are identical both sides, held together by `tools/parity` |
| no command: the linter is `lintFeature` plus the README's guard test (recursive walk, `ALLOW` register, strict bit) | **`gct-lint`**, contract agreed with the node sibling 2026-11-08: recursive sorted walk skipping hidden dirs, `target/` and `node_modules/`; paths printed as typed, walked ones joined with `/`; `path:line: severity[rule]: message` on stdout, summary on stderr; exit 1 on any error, unreadable path or empty directory; `--strict` the one bit; no allow list | gct's beta testers asked for a command; gnt's have not, and its 0.4.0 record keeps the library off the filesystem, which the command leaves untouched. Reopens when a gnt user asks: gnt would then ship the same contract, so `tools/parity` can diff the two commands' stdout byte for byte |
| `bindRunner(testFn)` + a `gherkin-node-test/vitest` adapter entry | **no analog** | node-only by nature: it rebinds registration onto a foreign JS runner's `test()`. The dialect and lint surface stay in lockstep; runner *hosting* is each sibling's own business |
| manifest refuses a RE-INVOKED body (vitest retry/repeats re-run the same registered fn) | **no code** — libtest-mimic invokes each trial closure at most once, so the hazard is structurally unreachable | same doctrine, different fence: the cross-process cousin (nextest's one-test-per-process model) is what gets refused here, at build time via nextest's env vars |
| manifest disabled by a parse error **at load** (validate-everything-first throws before registration) | no manifest is placed after the parse failure **trial** (`base :: parses`; the other files still run) | same end — a run that failed validation places nothing — reached through each sibling's own parse-failure channel |
| name-filter guard (0.12.0): per test **file** (one `runFeatures` call per file) on node, bun and Deno; a selection under which no scenario ran is red, and the runner's own checks don't count. Under vitest it is covered only with the reporter (no hook runs when every test is filtered out). The refusal names the filter text on node only (bun and Deno cannot read it). A skip pattern as a selection, the separate "only wip-held" message and the refusal of a second name filter are node-only. bun does not refuse a zero-match file when another file matched. node's `--test-only` with no pattern can run no scenario and stay green: a stated gap | same doctrine, per test **target** (one process): the refusal names the filter, any `--skip` patterns and the feature directory, and says to pick the target; exit status 101. **A second positional filter is refused before any trial, naming each; exit status 2.** `--ignored` and `--include-ignored` are not exempt (parked bodies really run there, and one that ran counts). A filter on a folder in which nothing can run (every scenario `@skip` or held in the debt register) is refused here and left alone by the sibling. Exempt: `--list` (a note only; but with a named refusal other than `all-unmet` and `unused-need`, or a fault of a file or of the folder, `--list` prints it and ends 101), and cargo-nextest when `--exact` is also given (it runs one trial per process) | each sibling can only see its own process or file, and each runtime owns its own filter flag, so the scope and the wording differ. Refusal text is runner-specific and not parity-compared; the shared scenarios are in gnt's `features/honest-run.feature` and proven here in `tests/guards-proof.rs` |
| role of a failing step (0.12.0): one stderr line just before the failure propagates; what the step threw is rethrown untouched. Printed for any failure inside the step loop, an undefined step and an args-consumption refusal included, because that line is the only place gnt names the failing step. A cleanup-only failure prints `cleanup failed`. The token `role: Given\|When\|Then\|unresolved` and the resolution of And, But and `*` are shared | **a `  role: ...` line inside the failure text**, after the whole panic message and before the `in <file>` line; the first line stays byte-for-byte as 0.11.1 printed it. **None for an undefined step (its text already names the step), the ambiguity refusal, or a cleanup-only failure** | information only on both sides: no tool should count or discard a failure by it. The two differ where each runner already did, or did not, name the step |
| no analog | **the `harness` module**: `patience`, `wait_for`, `wait_for_some`, `absence_window`, `absent_for`, `absent_until`, `harness_error`, `Features::patience_default`, reading `ABDD_TIME_SCALE` and an optional file named by `ABDD_MACHINE_ENV`; a `cause: patience` / `cause: harness` line after the role line and one header line on stderr | harness helpers, not Gherkin: projects on this runner each wrote their own waiting code and got the same things wrong. gnt would ship them as a `./harness` export and use the same two cause words; until then this row stands |
| **an early end is judged inside the process** (0.13.0): the runner's own check at the end of the process on Node, at the end of the test file on Deno, and the check `gnt-bun-test` on Bun | **a second process judges it**: `run()` starts the test binary again and runs the scenarios in that copy ([A supervised run](#a-supervised-run)). The code before `run()` runs twice, and `GCT_SUPERVISED_RUN` must stay in the environment. `copy-stopped`, `copy-start-failed`, `copy-end-unknown`, `copy-report-failed`, `second-run` and `unmet-scenario` are names of this runner only | the Rust standard library gives a process no code to run at its own exit, and no process sees the signal that kills it |
| `early-exit` names the scenario that was running | names **every** scenario that was running, in the order they started (`while these scenarios were running: "A :: one"; "A :: two"`) | the Rust harness runs tests on several threads at once |
| an exit with code 0 with no scenario running and none failed, "before every scenario had run" or "before every check of the runner had run", is red (`early-exit`) where the runner can tell a whole run from a selected one: on Node, and on Bun through its check. A selected run in which a scenario ran is not judged, nor is Deno, nor Bun without the check | **red in every run, a selected one too**, with the same name and words (`unplaced-manifest` where only the placing of a manifest was left): only the scenarios and the checks that the selection lets run count | the supervising process is told, before the first test starts, how many scenarios and how many checks the run is to run |
| the manifest is placed by the process that ran the scenarios (Node, Deno, vitest with the reporter), or by the check (Bun) | placed by **the supervising process**, after the copy has ended | only a process that outlives the run can know how it ended |
| a refusal that a step raised from a registry of its own, and caught, leaves the manifest placed on a red run (Node, Deno, vitest without the reporter). A refusal that step code caught is said again at the end of the run; one case of its own (`caught-refusal-green`: Node, Deno, vitest) ends green with no line | **that refusal withholds the manifest**; the run is red. A refusal that step code caught is said again at the end of `run()` when no trial failed. | one record for the process. `run()` never returns, so a process has one manifest; cargo runs each test target as its own process, so two targets never share a record |
| no `--list` flag of its own | **`--list` of a target with a named refusal (`all-unmet` and `unused-need` apart), or with a feature file or folder at fault, prints it and ends with exit status 101**, so cargo-nextest cannot list such a target | a list of tests that will not run as listed is not a clean answer |
| a faulty definer is refused before the folder's names are compared | **the folder's names are compared first**: `duplicate-feature-name` and `duplicate-test-name` come before any definer runs, and are then the only test of the folder | the names need only the files; neither order is fixed by a shared rule |
| a test name that begins with another title in brackets (`[skip] Pay :: refund` beside `Pay :: refund`) is accepted | **refused as `duplicate-test-name`** where the words in brackets are one of the four labels, `unbound`, `unmet`, `skip` and `todo` | the runner puts these labels before a test's name, and cargo-nextest then runs one of two equal names in place of both |
| `need(name, explanation, check)` passed in `needs`; a check that answers anything but `true` or `false` is refused at run time (`undecided-need`); `everyNeedMet` takes only `true` (`malformed-needs`) | **`.need(name, explanation, check)` with `check: Fn() -> bool`**, and `.every_need_met()` with no argument: any other answer does not compile. `undecided-need` is left for a check that panics; `malformed-needs` cannot occur | the compiler does the refusing |
| the faults of need tags: the run stops at the first refusal; a filter that reached unmet and parked scenarios only is `all-unmet`, counted over the folder | `unused-need` is also said beside `undeclared-need`; such a filter gets the line "matched only ignored scenarios in `<dir>`; no scenario ran", and `all-unmet` counts the scenarios the selection reached | built apart; the shared scenarios fix neither |
| an exit with code 0 right after the last scenario, where a manifest was asked for: on Node and Deno the manifest is placed during the exit and the run is green | **red** (`unplaced-manifest`, or `early-exit` while a check of the runner's own is still to end); the older manifest stays | the supervising process places a manifest only for a copy that said it had finished |
| two calls of the runner in one process: each has its own verdict and its own manifest | **one run for each process**: a second `run()` is refused (`second-run`), and a refusal withholds the manifest of the process | one supervised copy, one verdict |
| a project's own runner or wrapper, bound with `bindRunner`, is judged like any other call | **shut out**: only `run()` gives a verdict. The functions that run scenarios with nothing supervising are hidden, behind the cargo feature [`__unsupervised`](#the-feature-__unsupervised) | the JavaScript runner judges inside the test process; here the judge is a second process that only `run()` starts |
| an exit with code 0 while the steps are being defined is red: `early-exit`, "before every scenario had run" | red: `copy-stopped`, for any exit with code 0 before the tests are counted (`main`, a definer, the check of a need) | the supervising process does not know yet what was to run |
| every scenario ran, one failed, and an exit comes before the runner's own checks: the manifest is placed, since a row reads `failed` | **not placed**, whatever its rows read; both runs are red | as above: the copy did not say that it had finished |
| a selection in which no scenario ran, ended by an exit with code 0, prints the line of the name-filter guard (on Node; Deno and Bun without the check do not see it) | `copy-stopped` where no scenario was to run and no check of the runner's own was left to run (else `early-exit`), also for a `--list` or a `--bench` that was cut short | the supervising process sees that no scenario was to run, not why |
| a feature folder given relative to a Windows drive (`C:features`) is quoted as written in the older messages | resolved once and shown as any other path | the working folder can change after the path was given |
| a fault of the feature folder (missing, empty, unreadable, not a folder) under a name filter is green on vitest | red in every run | on vitest no hook runs when every test is filtered out |
| has none of the flags `--list`, `--bench` and `--ignored` | `--list`, `--bench`, and `--ignored` where nothing is parked, run no scenario and end with exit status 0, unless a refusal or a fault of a file or of the folder is on record | cargo hands these flags to every test target |

### What the JavaScript runner has alone

gherkin-node-test 0.13.0 prints refusals that this runner does not. For each,
this is why it is absent, or what this runner does in its place. Where a row
says how a run of this runner ends today, a test expects exactly that, and
turns red when it changes: in `tests/declared-limits.rs`, and for the manifest
under cargo-nextest in `tests/manifest-proof.rs`.

| The JavaScript runner | The Rust runner |
|---|---|
| **A timer still pending when a test file ends** is red (`pending-timer`) | Rust has no timer queue that outlives a step. The nearest thing is a thread that is still running when the last scenario ends. It is not seen and the run is green. Detecting it is possible only with false reds (see [Known limits](#known-limits), Threads). |
| **A worker whose failures the runtime cannot report** is red (`unreported-worker`), and a failure outside a step is red (`failure-outside-step`) | The counterpart is a panic on a thread that no step joined. It is not seen: the scenario is green. Detecting it is possible only with false reds. The fix is `std::thread::scope`, or joining the thread and unwrapping its result. |
| **A body run a second time** (a retry of the hosting runner) is refused for the manifest | Not possible here: the harness runs each test once and has no retry. cargo-nextest can retry, in a new process for each try, and the manifest is refused under cargo-nextest as a whole. |
| **A scenario that the test file skips itself** is red (`untagged-skip`) | A test file cannot skip a scenario: `run()` runs every one that the selection lets run, and no public function hands the tests to the caller. |
| **A step defined after matching began** is refused (`late-definition`) | Not possible through `Features`: a definer runs once, before any scenario, and a step cannot reach its registry. A `StepRegistry` used alone accepts a definition after a lookup. |
| **A refusal at load** also registers a failing test, so no runtime swallows it | A refusal at a definition is a panic before any test exists, and the target ends with exit status 101, also when `main` catches the panic. A refusal that a step raises and catches ends `run()` with exit status 101 too. |
| **A pattern with the global or the sticky flag** is refused (`stateful-flag`); a pattern or handler that cannot be read is refused (`unreadable-pattern`, `unreadable-handler`) | Not possible here. A pattern is a string and a handler is a closure of one fixed type: the compiler refuses anything else. The regex engine has no flag that makes a match depend on an earlier one, and refuses an unknown flag as an invalid pattern. |
| **`everyNeedMet` given anything but `true`** is refused (`malformed-needs`) | Not possible here: `.every_need_met()` takes no argument. |
| **The check that follows the tests on Bun**, `gnt-bun-test`, has refusals of its own: `no-bun-check`, `bun-report-unchanged`, `bun-report-missing`, `bun-report-scenarios-differ`, `bun-foreign-run`, `bun-start-failed`, `bun-exit-disagrees`, `bun-report-disagrees`, `bun-pending-file-changed`, `bun-check-argument`, `bun-shared-manifest` | None of these: there is no Bun here, and no report of another program to read. The supervising process judges the end of the run and places the manifest ([A supervised run](#a-supervised-run)). |
| **Name-filter messages** (on Node) say when a scenario the filter matched has no step code and is in no debt register, and when it matched only scenarios held in the register. For a skipped scenario they print the general line | One message for all: "matched only ignored scenarios in `<dir>`; no scenario ran". It does not say whether they are `@skip`, or unbound and held, or unbound and not held. Telling them apart is possible and is left for 0.14. |

## The linter role — under someone else's runner

Everything above assumes this is your runner. It doesn't have to be:
`lint_feature(text, filename)` exposes the same loud dialect gate, plus
deterministic spec lints, as a **pure function** — text in, findings out. No
filesystem, no environment, no trial registration; directory walking stays in
*your* code. Use it to hold `.feature` files to this dialect and quality
floor in a repo whose executor is something else (cucumber-rs — or keep the
files portable to the node sibling's runtimes).

**The runner does not run the linter.** `cargo test` on a runner target
reports what the parser refuses (the `dialect` errors and the
[named refusals](#named-refusals)) and none of the warnings below. To have
them, run `gct-lint`, or paste the guard test at the end of this section.

Findings carry `rule` / `severity` / `line` / `message`:

| Rule | Severity | Fires on |
|---|---|---|
| `dialect` | error | anything the rejection table above rejects — the exact `GherkinSyntaxError`, as a finding (the parser stops at the first violation, so it arrives alone) |
| `no-scenarios` | error | a `Feature:` header with no scenarios under it — the file enforces nothing and reads as passing. The same parser refusal as `dialect`, under its own rule name: "add a scenario or delete the file" is a different remedy than "fix this line" |
| `invisible-character` | error | a character a reader cannot see for what it is — the parser's [named refusal](#refused-characters-and-files-that-are-not-utf-8), as a finding |
| `near-miss-need-tag` | error | a word on a tag line that looks like a need tag and is not one (`@need:sandbox`, `@needs`, `needs:sandbox`) — the parser's named refusal, as a finding. The linter knows no declared need, so it judges only the shapes that are wrong in every project |
| `no-then` | warn | a scenario whose steps never resolve to `Then` — runs code, asserts nothing (`And`/`But`/`*` inherit the preceding primary keyword, across a `Background`) |
| `vague-then` | warn | a `Then`-resolved step containing *works · correctly · properly · as expected · handles · appropriate* — words that assert nothing checkable. The finding also names the trap in the fix: rewording the step down to what its binding proves narrows the contract, so either strengthen the binding or record the narrowing as a ruling. |
| `single-row-outline` | warn | a `Scenario Outline` with one `Examples` row — a scenario with extra ceremony, and usually a missing case |
| `near-miss-keyword` | warn | a silently dropped line that was almost certainly meant as syntax: a wrong-case step keyword inside a scenario or `Background` body (`when I add 5`, `GIVEN a counter`), or — anywhere — a construct header that isn't the one exact form the parser recognizes (`scenario: b`, `Scenario : b`, `SCENARIO OUTLINE: b`). Prose trips it too when a Feature description wraps a sentence so that a line begins with a construct word and a colon (`…would pass every contract` / `scenario: the wrong session moved, …`); rewrap the line. |
| `dropped-prose` | warn | any *other* line inside a scenario, outline, or `Background` body that the parser dropped as narrative — and any non-tag, non-comment line *above* the `Feature:` header. The floor under `near-miss-keyword`: no dropped line goes unaccounted. The `Feature` narrative (below the header) stays exempt |
| `duplicate-title` | error | a `Scenario` or `Scenario Outline` title already used earlier in the file — compared pre-expansion, because two outlines sharing a title expand to **byte-identical** trial names (the `[n]` suffix indexes rows within one outline, not across outlines); a post-expansion backstop catches source-distinct collisions (`adds 1 [1]`). An error because the runner refuses it too: a failing trial (the `@only` mechanism, additive — both copies still run), since a duplicated title silently breaks `cargo test -- '<substring>'` focus |
| `unused-column` | warn | an `Examples` column no `<placeholder>` in the outline's title, steps, or step tables ever references — a case someone wrote down that no assertion consumes. Reported at the header row's line; a warn because a leading label column kept for the human reader is legitimate style |
| `strict-tag` | error (strict only) | a `@skip` or `@only` tag, under `lint_feature_strict`. Reviewed output carries no silent debt or focus. `@todo` is deliberately exempt — the stale-@todo inversion polices it at *run* time |

`near-miss-keyword` is the counterpart to the near-miss *tag* the parser
already rejects outright (`@Skip`, `@Only`): keywords are exact, and anything
else on the line is narrative, dropped without a finding. A wrong-case step
keyword loses one requirement; a wrong-form `scenario:` is worse — the
scenario never exists and its steps silently merge into the *previous*
scenario, unseeable by the no-steps guard and `no-then` precisely because
there is no scenario to inspect. The rule reads the dropped lines off the
parse itself (`ParsedFeature.narrative`), so what the linter checks and what
the parser drops cannot drift apart. `Rule:` is exempt: its exact form is
itself a `dialect` error in this subset, so a near miss is not a rescue.

**Strict mode** is one bit: `lint_feature_strict(text, filename)` promotes
every warning to an error — same rule, same line, same message, nothing
removed or reworded — and adds the strict-only `strict-tag` rule. A
strict-clean file is clean in default mode by construction; there is no
relaxed mode. New rules enter only through the four admission tests of the
node sibling's `docs/lint-admission.md`, which binds this crate in lockstep.

Severity is descriptive, not policy: the wip-style debt register (filter by
rule) belongs in your guard test. Finding **text** is identical to
gherkin-node-test 0.13.0's `lintFeature` — the two linters are held together
differentially by `tools/parity` (byte-for-byte finding streams over shared
corpora and fuzzing), so a feature corpus linted here means the same thing
linted there. That is also why the `duplicate-title` message says
"name-filter selection" rather than naming either runner's flag: the message
is shared verbatim across siblings whose flags differ.

### From the command line: `gct-lint`

The crate also installs a command that runs the linter over your files:

```
cargo install gherkin-cargo-test --version 0.13.0-rc.1
gct-lint                      # lints ./features
gct-lint features/ extra.feature
gct-lint --strict features/   # warnings become errors, plus strict-tag
```

It prints one line per finding on stdout, in the same form as the guard test
below:

```
features/counter.feature:34: warn[no-then]: Scenario "skipped scenarios do not run" has no Then step — it runs code but asserts nothing
```

A summary (`gct-lint: 3 files, 0 errors, 1 warning`) goes to stderr, so
stdout holds only findings.

- **Paths.** Each path is a `.feature` file or a directory. Directories are
  walked recursively in sorted order, skipping hidden directories,
  `target/` and `node_modules/`. Symlinked directories are not followed. A
  file you name is linted whatever its extension and printed exactly as
  typed. A walked file is printed as the argument you typed, then `/`, then
  its path below it, with no other normalization (`./features` stays
  `./features`).
- **Exit status.** `0` when no finding is an error, so warnings alone pass.
  `1` on any error finding, an unreadable path, or a directory with no
  `.feature` files: a typo'd path never reads as a pass. `2` on an unknown
  option.
- **Strict.** `--strict` is the one bit that makes warnings fail. It runs
  `lint_feature_strict`, nothing else changes.
- **One dialect line per file.** The parser stops at its first fault
  (`dialect`, `no-scenarios`, `invisible-character` or `near-miss-need-tag`),
  so a broken file prints one line, not every fault in it.
- **No allow list.** Known debt belongs in a guard test's `ALLOW` register,
  next to the test that enforces it.
- **A file that is not UTF-8** prints one line on stdout,
  `path:line: error[not-utf8]: ...`, and counts as one error.

The command is a thin shell over `lint_feature`: it adds file handling,
the one refusal that needs a file's bytes (`not-utf8`) and an exit code, never
other findings. The library function still never
touches the filesystem. The node sibling has no command yet, but this
contract was agreed with it so that a later `gnt-lint` would print the same
stdout for the same tree.

### A guard test to paste

To make `cargo test` itself fail on lint findings, with a register for known
debt, paste this into `tests/feature_lint.rs`. It needs nothing beyond this
crate:

```rust
// tests/feature_lint.rs — every .feature file in FEATURES lints clean.
use gherkin_cargo_test::lint_feature; // or lint_feature_strict
use std::{fs, path::Path};

const FEATURES: &str = "features"; // relative to the crate root

// Known debt, by (file, rule) — e.g. ("features/legacy.feature", "no-then").
// An entry that no longer fires fails the test, so the list can only shrink.
const ALLOW: &[(&str, &str)] = &[];

#[test]
fn feature_files_lint_clean() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = fs::read_dir(root.join(FEATURES))
        .expect("read the features directory")
        .map(|e| e.expect("read a directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "feature"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no .feature files in {FEATURES}/");

    let (mut problems, mut used) = (Vec::new(), Vec::new());
    for path in &files {
        let rel = path.strip_prefix(root).unwrap_or(path);
        let name = rel.display().to_string().replace('\\', "/"); // keys match on Windows too
        let text = fs::read_to_string(path).expect("read a .feature file");
        for f in lint_feature(&text, &name) {
            let (sev, rule) = (f.severity.as_str(), f.rule.as_str());
            if ALLOW.contains(&(name.as_str(), rule)) {
                used.push((name.clone(), rule));
            } else {
                problems.push(format!("{name}:{}: {sev}[{rule}]: {}", f.line, f.message));
            }
        }
    }
    for (file, rule) in ALLOW {
        if !used.iter().any(|(f, r)| f == file && r == rule) {
            problems.push(format!(
                "stale ALLOW entry ({file:?}, {rule:?}) — delete it"
            ));
        }
    }
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}
```

Run it with `cargo test --test feature_lint`. A failure lists every finding
as `file:line: severity[rule]: message`:

```
features/counter.feature:34: warn[no-then]: Scenario "skipped scenarios do not run" has no Then step — it runs code but asserts nothing
```

Every finding fails the test, warnings included. A warning you have decided
to keep goes in `ALLOW`. The list works per file, like the runner's
`.wip()`. Swap in `lint_feature_strict` to also reject committed `@skip` and
`@only` tags. The walk is flat, like the runner's discovery: for a second
directory (a `features/design/` tier, say), copy the test and change
`FEATURES`.

## When *not* to use this

- You want the full Gherkin standard, tag-expression filtering, i18n, or
  living-documentation reports → **cucumber-rs**. That's a platform; this is
  one small crate.
- You need async step functions → **cucumber-rs** (steps here are sync
  closures; blocking IO in tests is fine).
- You only need a Gherkin *parser* → the **`gherkin`** crate.

The niche here is exactly: Gherkin on `cargo test`, minimal and macro-free,
loud by construction.

## API

| Export | Purpose |
|---|---|
| `Features::new(dir).feature(base, definer).wip(base).run()` | **high-level runner**: discover every `.feature`, scoped registries, typed worlds, guard trials; `.manifest(path)` opts into the [run manifest](#the-run-manifest). `run()` runs the trials in a second process that it supervises ([A supervised run](#a-supervised-run)) and never returns. Once for each process: a second call is refused (`second-run`) |
| `Features::need(name, explanation, check)` / `Features::every_need_met()` | declare a [host need](#host-needs-a-scenario-this-host-cannot-run) and its check (`Fn() -> bool`); say that this host has every need |
| `parse_feature(text, filename)` | parse → `ParsedFeature` (incl. `outlines: Vec<OutlineMeta>` and, new in 0.13.0, `tag_lines: Vec<TagLine>`); `Err(GherkinSyntaxError)` on unsupported/malformed syntax and on a refused character |
| `decode_feature(bytes, filename)` | a feature file's bytes → its text, with a leading byte-order mark left for the parser to skip; `Err(GherkinSyntaxError)` with the `not-utf8` refusal when the bytes are not UTF-8 |
| `lint_feature(text, filename)` | **linter**: dialect gate + spec lints as `Vec<LintFinding>` — pure text-in/findings-out, for use under another runner |
| `gct-lint [--strict] [PATH]...` | **command**: the linter over files and directories, one `path:line: severity[rule]: message` line per finding; exits 1 on any error finding (see [From the command line](#from-the-command-line-gct-lint)) |
| `StepRegistry<W>` | `.define(regex_src, fn)` (a [whole-sentence](#whole-sentence-patterns) pattern) / `.define_exact(text, fn)` / `.find(text)` / `.matching(text)` |
| `execute_steps(steps, &registry, world)` | run a flat step list against a world (LIFO `defer` cleanup included) |
| `check_bindings(&parsed, &registry, base, wip)` | the pure binding guard (ambiguity + unbound-step ratchet) |
| `Ctx<W>` | step context: `.world` + `.defer(f)` |
| `DataTable` | cucumber-compatible step table: `raw` / `rows` / `hashes` / `rows_hash` / `transpose` |
| `build_snippet(text)` | paste-ready step definition for an unbound step (body panics). One known edge: step text containing `"#` would break the emitted `r#"…"#` literal — write that regex by hand |
| `GherkinSyntaxError` | parse error; carries `.line` and `.rule` (`dialect`, `no-scenarios`, `invisible-character`, `near-miss-need-tag`, `not-utf8`), displays as `file:line: message` |
| `Features::patience_default(f)` | the project's default patience factor (0.01 to 1000; set once per process) |
| `harness::patience(base)` / `harness::absence_window(base)` | the limits: `base × default × ABDD_TIME_SCALE`, and `base × max(1, ABDD_TIME_SCALE)` (see [Waiting](#waiting)) |
| `harness::wait_for(what, base, predicate)` / `harness::wait_for_some(what, base, probe) -> T` | poll (up to 100 ms apart) until a poll sees it; on expiry fail with `cause: patience` |
| `harness::absent_for(what, base, forbidden)` / `harness::absent_until(what, forbidden, sentinel_what, base, sentinel)` | absence checks: a whole window, or until a later event |
| `harness::harness_error(message) -> !` | fail a step as the harness's fault, with `cause: harness` |

There is also a corpus checker for evaluating an existing feature suite
against this grammar before porting a project:

```sh
cargo run --example parse -- path/to/features/*.feature
```

A failing step's failure (from `execute_steps`, and so from every scenario
trial) starts with ``step `<Keyword> <text>` (feature line <N>) failed: <panic message>``
and then names the step's role on a line of its own, `  role: Given`,
`  role: When` or `  role: Then`. `And`, `But` and `*` take the role of the
nearest earlier Given/When/Then in the executed list (Background steps first);
with none, the line reads `  role: unresolved`. A step that failed through a
`harness` wait running out, or through `harness_error`, then gets
`  cause: patience` or `  cause: harness`; the mark is matched by message text, so another failure gets none unless it repeats a caught marked panic's exact text.
A cleanup failure has no step and no role line. The role is information for whoever reads a red. No tool
should count or discard a failure by it: a real catch can fail in a When (the
step asserts on the action's result), and a load-caused failure can look like
an ordinary Then assertion.

## Provenance

Ported guard-for-guard from [gherkin-node-test], which was extracted from
[ccr](https://github.com/bingh0/ccr) where it runs the acceptance layer of a
shipping CLI. The port is validated four ways: a conformance suite with a
rejection test for every guard above (`tests/conformance.rs`); an executed
proof that every runner guard actually *fires* — trials are built over fixture
features and run through libtest-mimic in-process, asserting pass/fail/ignored
counts (`tests/guards-proof.rs`); a real-world corpus check — the feature
suites of two shipping projects written for the JS sibling and for
vitest-cucumber (102 files, 507 scenarios) parse with zero rejections; and the
strongest of the four, because it's the only one where an independent
implementation vouches: the differential parity harness (`tools/parity`),
which holds this crate and the JS sibling to byte-identical parse trees, lint
findings, and error-message text over a curated corpus plus thousands of
seeded fuzz cases per run.

MIT © Bing Ho
