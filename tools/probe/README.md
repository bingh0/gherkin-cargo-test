# The platform probe, and how to read one CI run

Nobody may have a macOS or Windows machine at hand, so one CI run has to say what those systems really do. This
probe is one half of that. The other half is `tools/ci/run-targets.sh`, which runs every test target by itself and
keeps everything, and `tests/evidence/evidence.rs`, which makes a failing case show what it ran.

## What the probe asks

The assumptions of the runner's code, as questions to the system. It uses std only, is never published, judges
nothing and always ends with code 0. The groups, each a file or a function in `src/`:

| Group | Questions | The code that rests on them |
| --- | --- | --- |
| `system` | version, processors, toolchain, the programs the proofs start, how long a short sleep is | the proofs' waits |
| `checkout` | carriage returns in four of the repository's files, git's attributes and `core.autocrlf` | tests that read a repository file |
| `path` | the temporary folder and links to it, resolved and `\\?\` paths, relative places, short 8.3 names, `current_exe`, odd names | `lexical_absolute`, `relative_to` (`src/lib.rs`), `place_file` (`src/refusal.rs`), `identity` (`src/supervise.rs`) |
| `file` | removing, renaming and replacing a file that somebody holds, races of six threads, times, links, folders in the way | `src/placing.rs`, the run's file in `src/supervise.rs` |
| `process` | exit codes and signals, what a kill leaves, variables, arguments, start times, a binary that runs | `judge`, `identity` (`src/supervise.rs`), the proofs that copy their binary |

Run it here: `cargo run --manifest-path tools/probe/Cargo.toml --target-dir target/probe`.

## How to read the table

One row for each answer: a stable id (`file.removed-both.open`), the question, what happened, and for an error
its `std::io::ErrorKind` and the system's own code.

- Compare the same id of two systems. The Linux table is the one the code was written on.
- `ERROR ...` is an answer, not a fault of the probe.
- `NOT ASKED: ...` says why this system has no such question.
- `<group>.TROUBLE` means that the staging after the row above broke or hung: the answers of that part are missing.
- The rows that begin with "then" go on from the rows above them with the same first two words of the id.
- The race rows count each error by its step, kind and code. `NotFound` in `file.placing-race` is another run's doing
  and is there on every system; any other word is what the runner has to live with on that system. Its steps are
  tried once each, on purpose: the runner itself may try some of them again.
- The last line says `5 of 5 groups came to their end`. A table without that line was cut short.

## How to fetch and read a run

```sh
gh run list --branch <branch> --limit 3          # find the run's id
gh run view <id>                                 # which jobs failed
gh run download <id> --dir <an empty folder>     # every artifact; or: --name test-windows-latest
```

There are two artifacts for each system: `test-<system>` and `repeat-<system>`. Read them in this order:

1. `summary.md`: the table of the targets, then for each failed one the lines that name what failed. The run's page
   shows the same.
2. `probe.md` (in `test-<system>`): what the system does. `probe.stderr.txt` has the probe's build and its times.
3. `<target>.txt`: the whole output of a target. Search a failed one for `EVIDENCE`: each block holds the failure, the
   command, its arguments, working folder and variables, the exit status, both streams and the case's folder.
4. `kept/<target>/<case>/`: `evidence.txt` is that block, `folder/` the files as they were when the case failed. A link
   and a file above 1 MiB are not copied; a note stands in their place.
5. In `repeat-<system>`, `summary.md` says how many of ten runs passed. The outputs are `<target>.01.txt` and so on, and
   the kept folders `kept/<target>.01/`.

A target that was stopped at its time limit has exit code 124 and `run-targets: STOPPED` in its output.

The same, on one machine: `tools/ci/run-targets.sh <folder>`, or with `10 racing` or `10 <target> ...` after it.
To keep the folder of a failing case of one target: `GCT_TEST_KEEP=<folder> cargo test --test <target>`. Only the
tests' own code reads that variable.

## How to add a question

1. Find the group. Write the call in a function there and give the answer to `ask.told(id, question, &result)`, or to
   `ask.say(id, question, text)` when it is no `io::Result`.
2. Call a new function through `ask.part(...)`, so that a staging that breaks takes no other question with it.
3. A question this system cannot have: `ask.not_asked(id, question, why)`.
4. A question that needs another process: add a role to `src/roles.rs` and start it with `play_as("<role>")`.
5. Never change an id: the next reader compares it with an older run.
6. `cargo clippy` with `--target x86_64-pc-windows-gnu` checks the Windows branches on Linux, without running them.
