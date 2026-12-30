# 0.13.0-rc.1 release notes (release candidate): a release of refusals

**Names are frozen, words are open.** This is a release candidate. A test period
follows it, then the final release, 0.13.0. From this candidate on the names do
not change: the short fixed names of the refusals, the variable
`GCT_SUPERVISED_RUN` and the cargo feature `unsupervised-test-seam`. The words of
the messages stay open until the final release, so a tool matches
`error[<name>]` and never the words. The JavaScript runner, gherkin-node-test,
has its release candidate at the same time.

Cargo takes a release candidate only when it is named: write
`gherkin-cargo-test = "0.13.0-rc.1"`.

0.13.0 closes six known ways for a run to go green without earning it: a
pattern that binds part of a sentence; a character in a feature file that a
reader cannot see; two scenarios that share one test name; a step that ends
the process with a success code; a manifest written before the run is over;
and a scenario a host cannot run, which the runner could not tell from one
that ran. Each is now a refusal with a short fixed name, a red run, or a
manifest that is withheld. Every one of them is a refusal from the first day,
never a warning first.

The verdict has one edge, written the same in both runners' READMEs: the
verdict covers what a step returned or awaited, and the process's exit; it
does not cover work the step detached.

## What is new

- **Named refusals.** Each new refusal, but the one of a tag line below,
  prints `<place>: error[<name>]: <message>`. The place is the feature file and
  line, or the file and line of the code that made the definition, the
  declaration or the second call of `run()`; a refusal about a file of the
  manifest names that file, and one about how the run ended has no place. The
  message says what to do. The README has [one table of every
  name](../README.md#named-refusals).
- **Whole-sentence patterns.** A pattern given to `define` must start with
  `^` and end with `$`, so that it matches a whole sentence and never a part
  of one.
- **Refused characters.** A feature file that holds a character a reader
  cannot see for what it is, or bytes that are not UTF-8, is refused. A single
  byte-order mark at the start of a file is skipped.
- **Names that collide.** Two feature files of one folder with one feature
  name, and two scenarios with one test name, are refused.
- **The run is supervised.** `Features::run()` starts the test binary a second
  time and runs the scenarios in that copy. The first process watches how the
  copy ends. A copy that something ends early is red.
- **What cannot be written does not change the verdict.** A line of the
  runner that the standard error does not take is lost, and the run ends with
  the code it had. A run whose copy cannot write its report now stops at that
  moment, red.
- **One run for each process.** A second `run()` in one process is refused
  (`second-run`), and the two functions that ran scenarios with nothing
  supervising, `run_with` and `build_trials`, are no longer public. In the
  first process a panic inside `run()` ends the process at once with status
  101, so code of `main` after a `catch_unwind` around `run()` does not run.
- **The manifest is placed, never written over.** The copy writes the manifest
  beside its place as `<manifest>.pending`. The first process moves it in when
  the copy has ended as a complete run does. A run that ends early, and a run
  with a refusal, place nothing and leave the older manifest. A leftover
  temporary file is cleared only once it is more than 60 seconds old by this
  machine's clock, so that runs at once do not remove each other's file.
  Relative feature folders and manifest paths are resolved once, when the run
  builds its trials. A run whose second process reaches `run()` in another
  working folder than the first, or is about to run other feature files, another
  manifest's place or other names, is refused.
- **Which runs place it.** Only a full run: no name filter, no `--skip`, no
  `--ignored`, no `--list`, no `--bench`. A red run places it only if a row of
  it reads `failed`. In 0.12.0 a selection that left no scenario out, and a red
  run with no failed row, replaced the manifest.
- **A run with nothing to run, cut short, is red.** When no scenario was to run
  and something ends the copy with exit code 0 before it has finished, the run
  is red: `copy-stopped`, or `early-exit` where a check of the runner's own had
  failed or had not run, or `unplaced-manifest` where only the placing of a
  manifest was left.
- **Host needs.** A scenario that a host cannot run is tagged
  `@needs:<name>`; the project declares the need once with
  `.need(name, explanation, check)`. The scenario is not run there, keeps its
  step code, and is recorded in the manifest as `unmet`. `.every_need_met()`
  declares a host that must run everything. `unused-need` is judged in a full
  run only: a name filter, `--skip`, `--ignored`, `--list` and `--bench` do not
  judge it.

- **What a tag line holds.** A tag line holds only tags, each with its own
  `@`. A word that begins with `#` begins a comment (`@needs:x # note`). A
  word with no `@` before it refuses the file, in every project: `<file>:<line>:
  the word <word> on this tag line is not a tag — a line that begins with @
  holds only tags, each with its own @; begin a line of prose with another
  word`. It is a plain parse error with no name.

## The upgrade section

### Who turns red on upgrade, and the fix

Measured before this release, by reading and by running the checks over the
files. Then the two suites of the first project below were run on a copy,
with 0.12.0 and with 0.13.0-rc.1: all 948 tests ended the same way, and both
manifests were the same byte for byte.

- **Patterns.** The 258 patterns in the step code of one project that uses
  the runner: none is refused. In this repository the only patterns refused
  were six written loose on purpose, in tests about ambiguous steps.
- **Refused characters.** The 37 feature files of this repository, 34 of a
  second project and 705 of the JavaScript runner's repository: none is
  refused.
- **Names.** The 19 folders of feature files in this repository and the 2
  folders of the second project: none is refused.
- **Need tags.** 143 tag lines in this repository and 2,297 in the 134
  feature files of the first project: no need tag, and no word that looks
  like one. None of those tag lines holds a word with no `@`, so none is
  refused or read otherwise for what a tag line holds.

The filter line "matched only ignored scenarios in `<dir>`; nothing ran" now
ends "no scenario ran": a check of the runner's own may have run. Under
`--bench`, a filter that matches only such a check now reads "ran no
scenario".

What turns red, and the fix:

- **A run of a part of a folder, and `--list`, are red (101)** while any
  feature file of the folder does not parse or cannot be read, or the folder is
  missing, empty, unreadable or not a folder. In 0.12.0 a name filter,
  `--skip`, `--exact`, `--ignored` or `--bench` could be green over a broken
  file. These faults keep their words and have no name. Fix: mend the file or
  the path. An editor's lock link beside an unsaved file (`.#a.feature`) is
  such a file.

- **A pattern that does not start with `^` and end with `$`, that has a bar
  outside every group, or that has the multi-line flag**: `whole-sentence`.
  The test target stops before any scenario, with exit status 101. Fix: write
  the pattern as the message shows.
- **A feature file with a refused character, or one that is not UTF-8**:
  `invisible-character` or `not-utf8`. The check `<file> :: parses` of that
  file fails and nothing of the file runs; the other files run. Fix: remove
  the character, or save the file as UTF-8. Where the character is what the
  scenario is about, write a visible stand-in in the feature file and build
  the real character in step code.
- **Two feature files of one folder that declare one feature name, or two
  scenarios that would get one test name**: `duplicate-feature-name` or
  `duplicate-test-name`. One failing test named `refused: <name>` is the whole
  run of that folder; no scenario of it runs. So is a scenario whose test
  name begins with a label of the runner (`[skip]`, `[todo]`, `[unmet]`,
  `[unbound]`) and goes on as the test name of another scenario of the folder,
  such as a feature `[skip] Pay` beside a feature `Pay`, each with a scenario
  `refund`. Fix: rename one.
- **A tag line with a word that looks like a need tag and is not one**
  (`@need:sandbox`, `@needs`, or `needs:sandbox` with no `@`):
  `near-miss-need-tag`. Fix: write `@needs:` and the name, or rename the tag.
- **A feature file with a word on a tag line that is not a tag** (`@smoke
  review`, or a line of prose that begins with `@`) no longer parses, in every
  project: the check `<file> :: parses` fails and nothing of the file runs. Fix:
  remove the word, give it its own `@`, or put it at the end of the line behind
  a `#` (everything from the `#` on is a comment, tags too). Write a line of
  prose as a `#` comment: one that only begins with another word is dropped
  between scenarios, and `gct-lint --strict` reports it as `dropped-prose`.
- **A scenario that was parked, or marked `@todo`, by a tag behind a `#`**
  (`@smoke # @skip was here once`, `@smoke # @todo`) now runs without it: the
  words from the `#` on are a comment. It can turn red. Fix: where the tag is
  still wanted, write it before the `#`.
- **Code that ends the process with code 0** (`std::process::exit(0)`)
  while a scenario is running, after a scenario failed, after a check of the
  runner's own failed, before every scenario has run, or before every check of
  the runner's own has run: `early-exit`, exit status 101. Where a definer, the
  check of a need or the second process's `main` makes the exit, or a refusal is
  on record that no check has shown, the name is `copy-stopped`. Any other run
  cut with code 0 in which a scenario or a check of the runner's own was still
  due says `early-exit`; `unplaced-manifest` is for a run in which only the
  placing was left. All are red, 101. In 0.12.0 such a run
  was green. Fix: remove the exit call, or let the step panic.
- **A definer, or the check of a need, that ends the process with code 0**:
  `copy-stopped`, 101. So is a `main` that does it in the second process only.
  In 0.12.0 such an exit was green with no scenario run. An exit in `main` that
  both processes make before `run()` is still green and unseen: write
  `fn main() -> !` and do not end the process there.
- **Code that ends the process with code 0 after the last scenario** of a full
  run with `.manifest(...)`: red, 101, and the older manifest stays. It is
  `early-exit` while a check of the runner's own is still to run, and
  `unplaced-manifest` once every one has ended.
  Without a manifest such a run stays green once the runner's own checks have
  ended, unless it had no scenario to run (`copy-stopped`). Fix: let the process
  end by itself.
- **A lane that passes a flag to every target** (`--skip slow`) no longer
  refreshes the manifest, also where the flag leaves no scenario out, and
  neither does a red run in which no row reads `failed`. The colour does not
  change. Fix: place the manifest from a run with no name filter, `--skip`,
  `--ignored`, `--list` or `--bench`.
- **Something that ends the test process early in another way** (another exit
  code, a signal, an abort): one `copy-stopped` line is added to the output.
  Such a run was red before too; an exit code other than 0 is kept.
- **A script that stops the test process by its process id** now stops the
  supervising process only: the copy runs on to its end, and its manifest is
  not placed. In 0.12.0 there was one process, and the run stopped. Until the
  copy ends, a script that reads the run's output waits for it, also past a
  time limit of its own. Fix: send the signal to the process group of the test,
  which holds both processes.
- **Code before `run()` in a test target's `main`** now runs twice, once in
  each process. Code there that must run once (it takes a port or a lock, it
  creates a folder that must not exist) fails the second time. Fix: move it
  into a step, or into a definer (the function given to `.feature`): both run
  in the copy only.
- **A `main` whose two processes run different things** is refused. The second
  process starts in the folder `main` had at `run()`, and `main` runs again
  there. Where it then comes to `run()` in another working folder, or with
  other feature files (their names or their text), another place of the
  manifest, or other names given to `.feature`, `.wip`, `.wip_scenarios`,
  `.need` or `.every_need_met()`, the run is red with `copy-start-failed` and
  no scenario runs. A `main` that moves by a path that depends on the working
  folder, or that takes a path from the working folder and then moves, meets
  this; so does one that writes a time or a random value into a feature file,
  or gives each process a manifest path of its own. A run in which a feature
  file is saved between the first process's reading and the second's comparison
  is refused too: run it again. A file saved after the second process has
  compared is not compared: that process reads the files more than once, and a
  file changed in that time can get past the checks over all the files (names
  that collide, need tags). The feature folder's place is not compared: another
  folder with the same files is run, and the manifest's rows name it. Fix: let
  `main` take
  every path it uses, and the folder it changes to, from
  `env!("CARGO_MANIFEST_DIR")` or from another fixed path, and none from the
  working folder. Where the second change of folder fails and `main` panics or
  exits, the run is red with `copy-stopped`.
- **A value `main` takes for its steps** from the working folder before it
  moves (a program's path, a settings file) is not compared: the second process
  takes it from the new folder, and nothing is refused. Fix: take it from
  `env!("CARGO_MANIFEST_DIR")`.
- **A `main` that clears the environment** before `run()` must keep the
  variable `GCT_SUPERVISED_RUN`. Without it each copy starts another copy, and
  the run is refused with `copy-start-failed` after 32 of them. A `main` that
  also gives each process a new temporary folder, or removes the runner's files
  from it, starts copies without end.
- **A temporary folder inside the project** (`TMPDIR` set to a folder of the
  package, for example): `copy-start-failed`, and no scenario runs. Fix: set
  the temporary folder outside the project.
- **Code that reads the manifest inside the run that writes it** (a step, a
  cleanup) finds no manifest of this run: it is placed after the copy has
  ended. Fix: read it after the test process has ended.
- **Code that calls `run_with` or `build_trials`, or names `RunReport`**, no
  longer compiles. Call `run()`, once in each test target. To clean up after
  the run, start the test binary from a process of your own and clean up when
  it has ended ([A supervised run](../README.md#a-supervised-run)). The two
  functions are now `__unsupervised_run_with` and
  `__unsupervised_build_trials`, hidden, and in a build only with the cargo
  feature `unsupervised-test-seam`. They are for the proofs of this crate:
  nothing they run is supervised. Cargo joins the features of a workspace, so
  one member's choice reaches the others.
- **A second `run()` in one process** (from a definer, the check of a need, a
  step, a thread, or, in the copy, after a caught panic of the first call):
  `second-run`, exit status 101. In 0.12.0 such a run could be green with
  scenarios unrun. Fix: call `run()` once, as the last act of `main`, and give each feature
  folder a test target of its own. A call that would have come after the first
  run ended is still never made: a loop that calls `run()` for each folder runs
  the first folder only.
- **A file of your own named `<manifest>.pending`**: `foreign-pending-file`,
  and no scenario runs. Fix: move or remove it.
- **Code that builds a `ParsedFeature` field by field, or takes one apart
  without `..`**, no longer compiles: the struct has the new public field
  `tag_lines`. **Code that matches `LintRule` without a `_` arm** no longer
  compiles: the enum has the new variants `InvisibleCharacter` and
  `NearMissNeedTag`. Fix: add `..` or the arm.
- **A script that reads the error stream of `gct-lint` for a file that is not
  UTF-8**: the line is now a finding on standard output, with the name
  `not-utf8`, and counts as one error.
- Add `*.ndjson.pending` and `*.ndjson.pending.*` to `.gitignore`. A run that
  was killed, whose manifest could not be placed, whose copy's end the system
  did not report (`copy-end-unknown`), whose last report could not be written
  or whose report the first process could not read (`copy-report-failed`), or that a second call of `run()`, or an exit or a
  refusal of a left-over thread, ended or turned red after the pending file was
  written, leaves `<manifest>.pending` beside the manifest; a run killed, or
  ended by another of its threads, while it writes can leave
  `<manifest>.pending.<id>`. The next run that places the manifest
  clears both, the second once it is more than 60 seconds old; on Windows it
  also stays while another program has it open.

Add two guards to each test file, against greens that the runner cannot see
(the quick start of the README has both). Write `fn main() -> !`: a `main` that
returns early, or that forgets `.run()`, then does not compile. A `main` that
ends the process itself (`std::process::exit(0)`) still compiles, also after it
built a `Features` that it never ran. Put beside it
this test, which fails when the target lacks `harness = false`, where cargo
otherwise prints `running 0 tests` and is green:

```rust
#[test]
fn harness_false_is_missing() {
    panic!("add `harness = false` to this target in Cargo.toml: its main never ran");
}
```

Refusals that existed in 0.12.0 have no name and keep their words, but for the
end of one filter line, which now reads "no scenario ran". In 0.13.0
only the refusals it adds carry one.

### Every new refusal, its message and its fix

The message as printed after `error[<name>]: `; `<...>` marks what the runner
fills in. The message says what to do, in its last sentences.

| Name | Message |
|---|---|
| `whole-sentence` | the pattern `<pattern>` is not written in the whole-sentence form: `<each fault: it does not start with ^ / it does not end with $ / it has a bar outside every group / it has the multi-line flag>`. Write it as `<the accepted form>`.`< The pattern begins with \B, which looks at the text before it; in the form shown nothing comes before it, so check that the form still matches what you meant.>` The pattern may still be correct; it is refused because the check reads how a pattern is written, never what it means. |
| `invisible-character` | column `<column>` holds U+`<code point>` `<name>`, a character a reader cannot see for what it is. Nothing from this file runs. Remove or replace it; a text that needs it names it by its number and builds it in step code. |
| `not-utf8` | the file holds a sequence of bytes that is not valid UTF-8, beginning with the byte 0x`<byte>` (a file saved in an older encoding holds bytes like it). Nothing from this file runs, and no bad byte is read as a replacement character. Save the file as UTF-8. |
| `duplicate-feature-name` | the feature name "`<name>`" is also declared by `<file>:<line>`. Give each feature file in a folder a name of its own. |
| `duplicate-test-name` | the scenario "`<title>`" has the test name "`<test name>`", which the scenario "`<other title>`" at `<file>:<line>` also has. A test name points at one scenario; rename one of them, avoiding " :: " inside a feature name or title. |
| `undeclared-need` | the tag @needs:`<name>` names the need "`<name>`", which the needs of "`<dir>`" do not declare. Declare it there once, with a sentence and a check, or pass the existing declaration to "`<dir>`", or remove the tag. |
| `unused-need` | the needs of "`<dir>`" declare "`<name>`", and no scenario in "`<dir>`" carries @needs:`<name>`. Remove it from the needs of "`<dir>`", or tag the scenarios there that need it. |
| `unexplained-need` | the need "`<name>`" `<has no explanation / is explained in one word ("<word>")>`. Explain it in a sentence, such as "These scenarios start a sandbox, and this host cannot make one." |
| `undecided-need` | the check of the need "`<name>`" raised an error: `<the panic's message>`. A need is never taken as present or lacking on a guess. Make the check answer true or false, at once and without waiting. |
| `duplicate-need` | the need "`<name>`" is declared a second time; the first declaration is at `<place>`. A need has one declaration: keep one. |
| `invalid-need-name` | the need name "`<name>`" cannot be written in a need tag. Use lowercase letters, digits and hyphens, beginning with a letter, such as "sandbox-tool". |
| `near-miss-need-tag` | `<the tag <tag> / the word <word> on this tag line>` looks like a need tag and is not one. Write a need tag as @needs: and the need's name, in lowercase letters, digits and hyphens, beginning with a letter, such as @needs:sandbox; put each tag after its own @. |
| `host-lacks-need` | this host is declared to have every need, and the check of the need "`<name>`" answered no. Give the host what it lacks, or stop declaring that it has every need. |
| `all-unmet` | no scenario ran in "`<dir>`"`< under the name filter "<filter>">`: `<count>` scenario(s) need what this host lacks (`<needs>`)`< and the rest are skipped>`. A run in which nothing ran is never green. Run it on a host that has `<needs>`, or choose other scenarios. |
| `early-exit` | the process ended early, with code 0, `<while the scenario "<test name>" was running / while these scenarios were running: "<test name>"; "<test name>" / after the scenario "<test name>" had failed / after the runner's own check "<check name>" had failed / before every scenario had run / before every check of the runner had run>`. The run is red. `<Remove the exit call, or let the step fail. (the two forms with a scenario running) / Remove the exit call. (every other form)>` |
| `copy-stopped` | the supervised copy `<was stopped by signal <number> / ended with code <code>>` before it finished. The run is red`< with code <code>>`. Code of the test program may have ended the process (main, a definer, the check of a need, or a step), or something outside stopped it, such as a job's time limit. Find which: the output above may show it. |
| `copy-start-failed` | the supervised copy of `<test binary>` could not start the run: `<why>`. This run ran no scenario; the runner never runs without supervision. Fix the cause named and run again. |
| `copy-end-unknown` | the supervised copy ran, but the system does not say how it ended: `<the system's reason>`. The run is red and places no manifest. On Unix, do not start the test binary with the signal SIGCHLD ignored, and let no code in main wait for a process it did not start. |
| `copy-report-failed` | the supervised copy cannot write its report to the run's file in the system's temporary folder: `<the system's reason>`. The run is red: what is not reported cannot be judged. Make sure that this process can write there (a full disk or a limit on file size prevents it), and run again. |
| `unmet-scenario` | "`<test name>`" was not run: it needs what this host lacks, and --ignored and --include-ignored do not change that. It needs `<need>`: `<explanation>` Run it on a host that has it, or leave the flag out. |
| `unplaced-manifest` | the run ended before its manifest `<path>` was placed. Where a manifest was asked for and none is placed, the run cannot be green. Let the process end by itself after the last scenario. |
| `manifest-placing-failed` | the manifest could not be placed when the process ended: `<reason>`. The run is red. Make the manifest's path one this process can write, a file in a folder that exists, and run again. |
| `foreign-pending-file` | this file has the name of the manifest's pending file and does not carry the runner's mark, so the runner does not touch it and writes no manifest. Move or remove it. |
| `second-run` | run() was called a second time in this process. One process gives one verdict, so the run is red. Call run() once, as the last act of main, and give each feature folder a test target of its own. |

`manifest-placing-failed` has a second message, for a manifest that is in its
place while the run's own pending file could not be removed: "the manifest was
placed, and its pending file could not be removed: `<reason>`. The run is red.
Remove that file, make sure this process can remove files in its folder, and
run again."

`copy-report-failed` has a second message, from the first process, which cannot
read the report: "the report of the supervised copy cannot be read:
`<reason>`. The run is red: what is not reported cannot be judged."

`undeclared-need` has a second message too, as the failing test of a scenario
whose tag names the need, so one run can show that name more than once: "this
scenario was not run: its tag @needs:`<name>` names a need that the needs of
"`<dir>`" do not declare. Declare it, or remove the tag."

### A wrapper skip becomes a declared host need

This heading is in the JavaScript runner's notes. Its Rust form is a `main`
that returns before `run()` on some hosts: the runner does not see it, so tag
the scenarios, declare the need and always call `run()`. A project that kept
such scenarios
out of a host's run in another way (a name filter in a script, a `@skip` tag
on some hosts) can now tag them `@needs:<name>` and declare the need:

```rust
use gherkin_cargo_test::{Features, StepRegistry};
use std::process::Command;

#[derive(Default)]
struct Jobs;

fn job_steps(_reg: &mut StepRegistry<Jobs>) {}

fn main() -> ! {
    Features::new("features")
        .feature("jobs", job_steps)
        .need(
            "sandbox",
            "These scenarios start a sandbox, and this host cannot make one.",
            || Command::new("bwrap").arg("--version").output().is_ok_and(|o| o.status.success()),
        )
        .manifest("features/run-manifest.ndjson")
        .run()
}
```

The check depends on the host only, and answers `true` or `false` at once.
A lane that passes `--ignored` or `--include-ignored` turns red on a host that
lacks the need: the scenario's test fails (`unmet-scenario`) and nothing of it
runs. Leave the flag out there.

**An outline row that needs something its neighbours do not.** A need tag
stands on a feature, a scenario or an outline, not on one row. Move such a row
into a scenario of its own, or into an outline of its own that carries the
tag.

### The new manifest status `unmet`, and its readers

A scenario this host could not run is recorded with the status `unmet`. The
manifest's format version does not change (`{"run-manifest":1}`): a new status
value is not a format change. Manifests of two hosts can now differ (`unmet`
on one, `passed` on the other).

- **gherkin-trace 0.4.0** reads `unmet` and the need tags: upgrade to it before
  you adopt them. 0.3.0 reads the status only, and older versions refuse a
  manifest that holds it.
- From 0.4.0 it lists a change of a scenario's needs as a change after review.
  Adopting need tags on scenarios already reviewed is such a change: sanction
  it in gherkin-trace as you sanction any reviewed change.

### The differences between the runners

The README table
[Deviations from gherkin-node-test](../README.md#deviations-from-gherkin-node-test)
lists each difference from the JavaScript runner. Among the rows that 0.13.0
adds: the run is supervised by a second process; at an early exit every
scenario that was running is named; an exit with code 0 before every scenario
or every check of the runner's own had run is red under a name filter too; the
check of a need is a function that returns `bool`, so an answer other than yes
or no does not compile; a refusal that a step raised from a registry of its
own, and caught, withholds the manifest, which the JavaScript runner places on
Node, Deno and vitest without the reporter; `--list` of a target with a refusal
other than `all-unmet` and `unused-need`, or with a feature file or folder at
fault, ends with exit status 101; an exit with code 0 right after the last
scenario of a run that asked for a manifest is red here (`unplaced-manifest`, or
`early-exit` while a check of the runner's own is still to run)
and green in the JavaScript runner on Node and Deno, which place it; a selected
run cut short after one of its scenarios passed is red here and green there; a
step that starts work and does not wait for it is green here and red there; an
exit while steps are being defined is `copy-stopped` here and `early-exit`
there; a runner or a wrapper of the project's own is judged there and has no
public way in here. [What the JavaScript runner has
alone](../README.md#what-the-javascript-runner-has-alone)
says, for each refusal of the JavaScript runner that this runner does not
print, why it is absent or what this runner does in its place.

### What a project must do

1. Ignore `*.ndjson.pending` and `*.ndjson.pending.*` in git.
2. Keep `GCT_SUPERVISED_RUN` in the environment that reaches `run()`. Every
   process a step starts inherits it; nothing but the runner should set it.
3. Keep code that must run once out of `main` before `run()`: it runs in both
   processes.
4. Call `run()` once in each test target, as the last act of `main`.
5. Add `..` where code builds or takes apart a `ParsedFeature`, and a `_` arm
   where it matches `LintRule`.
6. Upgrade gherkin-trace to 0.4.0 before the first need tag.

## Names whose words the build chose or changed

The two runners share one list of names, each with the pattern of its message.
Its names are approved, and from this release candidate on they do not change.
The words stay open until the final release. The words below were chosen in the
build, or differ from that list. `RefusalName` in `src/refusal.rs` holds the
names that are printed.

- `not-utf8`: a name added to that list in the build, with the JavaScript
  runner's words.
- `manifest-placing-failed`: the JavaScript runner's name and words, which this
  runner prints too.
- `manifest-placing-failed` when the manifest is in its place and its pending
  file cannot be removed: words of this runner, which the JavaScript runner has
  taken for the case.
- `GCT_SUPERVISED_RUN`: the name of the variable that tells a copy it is
  supervised. Chosen in the build.
- `second-run`: a name of this runner only, admitted on 2026-12-29.
- `copy-end-unknown` and `copy-report-failed`: names for two red lines that had
  none. The names are fixed; their words are open until the final release.
- `unmet-scenario`: a name of this runner only, and its words.
  `undeclared-need` also names the failing test of a scenario whose tag
  names the need: "this scenario was not run: its tag @needs:`<name>` names a
  need that the needs of "`<dir>`" do not declare. Declare it, or remove the
  tag."
- `copy-stopped`: the signal is printed as its number. A copy ending with code
  0 before it finished is `early-exit`, except where it had not yet counted its
  tests, where no scenario was to run and no check of the runner's own was left
  to run, and where a refusal on record or its own red end is the only cause
  that is known: these are `copy-stopped`, with "ended with code 0".
- `early-exit`, three forms that the list does not have. Their lines end "The
  run is red. Remove the exit call.": no step is running, so nothing is said of
  one. "before every scenario had run": an exit with code 0 between two
  scenarios or before the first, once the tests are counted, with none running,
  none failed, no check of the runner's own failed, and no refusal or fault on
  record that no check has shown (with one, the line is `copy-stopped`, also
  where scenarios are unrun). "before every check of the runner had run": an
  exit with code 0 when every scenario that was to run had passed and nothing
  is on record, before a check of the runner's own that the run was to run had
  ended, also where the run owed a manifest (one was asked for, and the run is
  a full run): `unplaced-manifest` is for a run in which only the placing was
  left. "after
  the runner's own check "`<check name>`" had failed": an exit with code 0 with
  no scenario running or failed and a check of the runner's own failed; where
  several failed, the first is named.
- `copy-start-failed`: the frame, "could not start the run: `<why>`. This run
  ran no scenario; ...", and the reason for `run()` reached in another working
  folder than the first process's. These reasons were worded in the build: "it
  was about to run something else than the first process", the temporary folder
  inside the project, too many runs waiting, and more than 8 runs nested.
- `early-exit`: the form for several scenarios running at once (each test name
  in quotes, joined by "; ").
- `duplicate-test-name`: the text adds the other scenario's title to the
  message in the list, as the JavaScript runner's built text does.
- `whole-sentence`: every Rust spelling of the multi-line flag is "it has the
  multi-line flag"; the pattern is printed as the value of the string.
- `all-unmet`: `--skip` alone is printed as "under the name filter", with no
  pattern.
- Lines with no name: "the manifest `<path>` was withheld: the run is red and
  no row of it reads failed. A manifest already in that place is not this
  run's.", for a full run that is red with no `failed` row, where nothing else
  withholds the manifest; `refused: <name>`, the name of the failing test that
  carries a refusal of a folder; the label `[unmet]` in test names;
  `<file>:<line>: unmet: "<test name>" was not run on this host. It needs
  <need>: <explanation>`; the prefix `gherkin-cargo-test: ` before a refusal
  that no failing test showed; `<file>:<line>: the word <word> on this tag line
  is not a tag — a line that begins with @ holds only tags, each with its own
  @; begin a line of prose with another word` (one text for both runners, open
  until the final release).
- New public names of the library: `Features::need`,
  `Features::every_need_met`, `decode_feature`, `ParsedFeature::tag_lines`,
  `TagLine`, `LintRule::InvisibleCharacter` and `LintRule::NearMissNeedTag`
  (printed `invisible-character` and `near-miss-need-tag`).
- The words of a check that finds a sentence with no step code differ between
  the runners, as they did in 0.12.0 ("would register as ignored (reported
  green) ... mark '`<file>`' as .wip()" here). They are unchanged.

## Known limits

The README states every limit in one place:
[Known limits](../README.md#known-limits). The ones a project meets first:

- The runner guards against accident and against the cheap shortcut to a green
  result, not against code written to deceive it.
- A panic on a thread that no step joined, and a thread still running when the
  last scenario ends, are not seen.
- Nothing watches the supervising process: a thread that `main` started before
  `run()` and that ends that process with code 0 ends the run green.
- An early end is seen by `run()` only. A call of `run()` that would have come
  after the first run ended is never made.
- A setting (`ABDD_TIME_SCALE`, `ABDD_MACHINE_ENV`) that is bad in the second
  process only is not refused.
- With cargo-nextest's variable set, a file of another program under the
  manifest's pending name is not refused.
- A lost report on a starved system, or a second `run()` that holds the lock
  of standard error, can hang a run; in one moment of a lost report a run can
  be green over a refusal.
- `--list` of a test target with a refusal other than `all-unmet` and
  `unused-need`, or with a feature file or folder at fault, ends with exit
  status 101, so cargo-nextest cannot list such a target.
- Under cargo-nextest a manifest is refused (as in 0.12.0), `unused-need` is
  never judged, and the line of a scenario this host cannot run is not
  printed.
- Not yet true in 0.13.0: a run in which nothing ran, because every scenario of
  the folder is `@skip` or held, is green, its manifest is placed, and no line
  says so (red from 0.14). The runner runs no lint. It has no line of its own
  for a `@skip` or held scenario (cargo's list shows a label), nor for a run
  that was a selected one. A selection that leaves out the check of step
  definitions can be green over a scenario with no step code that no register
  holds. An early end names none of the scenarios it never
  reached, and a broken feature file does not say that the scenarios of the good
  file beside it ran. A keyword written nearly right (`scenario:`, `then`) is
  dropped with no line; `gct-lint --strict` reports it. The whole list, "Not yet
  true in 0.13.0", is in the README's [Known limits](../README.md#known-limits).

## How it was checked

Each behaviour is proved by tests that run a real test binary in a child
process, as cargo runs it, and read its output and exit status. Before each
part of the release was merged, the whole suite ran green on Linux with the
stable toolchain and with Rust 1.85, with `cargo clippy` and `cargo fmt`
clean. The contract's scenarios are shared with the JavaScript runner and run
here through the runner itself (`tests/features-0.13.rs`); those not built
here are held in its register, each under the reason. An outline that holds
rows of both runners is held there by its one title. Its rows for this runner
that have step code run all the same, and for four outlines the target itself
proves that those rows ran and passed; the rest are proved by other tests of
this repository. Two rows of the scenario "The Rust runner's
supervised copy stopped from outside is red" (an interrupt from the keyboard, a
kill from a job that timed out) are proved with a signal to the second process
alone. One that reaches both processes, as an interrupt from the keyboard does,
ends the run with no line of the runner, and the system records how the test
process ended.

Not run:

- **Windows and macOS.** 0.13.0 has run there only in this repository's CI
  (every test target, and the targets that start processes or race ten times
  each), never in another project. On Windows a killed process has a code, 1,
  and no signal: a killed copy ends the run with exit status 1, and its line
  reads "ended with code 1".
- **cargo-nextest.** It was not installed on the build machine. Its case was
  imitated by setting its variable and passing `--exact`.
- The suites of other projects, apart from the one named in the upgrade
  section. The other measurements there were made by reading and by running
  the checks over the files.
