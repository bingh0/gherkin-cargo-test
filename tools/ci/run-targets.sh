#!/usr/bin/env bash
# Runs every test target by itself, so that one target's failure (or its end by
# force) hides no other's, and writes down all of it. CI calls it; it runs the
# same way on any machine with bash 3.2 or later.
#
#   tools/ci/run-targets.sh <folder>             every target, once
#   tools/ci/run-targets.sh <folder> 10 racing   the targets that start processes
#                                                or threads, ten times each
#   tools/ci/run-targets.sh <folder> 10 lib supervised-copy     these
#
# The folder receives:
#   summary.md         the table, also added to the job's summary
#   build.txt          the build's output
#   <target>.txt       the whole output (repeated: <target>.01.txt, .02.txt ...)
#   kept/<target>/     the folders of failed cases (GCT_TEST_KEEP), each with
#                      its evidence.txt (repeated: kept/<target>.01/ ...)
#
# RUN_LIMIT: the seconds one run of a target may take (default 900).
# It ends with 1 when a run failed, and with 2 when it was called wrongly.
set -u

if [ $# -lt 1 ]; then
  echo "usage: run-targets.sh <folder> [times] [racing | target ...]" >&2
  exit 2
fi
cd "$(dirname "$0")/../.." || exit 2
mkdir -p "$1/kept" || exit 2
out=$(cd "$1" && pwd)
shift
times=${1:-1}
[ $# -gt 0 ] && shift
limit=${RUN_LIMIT:-900}

# A program that is not of this shell reads a Windows path.
native() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else echo "$1"; fi
}

export RUST_BACKTRACE="${RUST_BACKTRACE:-1}"
export CARGO_TERM_COLOR=never
summary="$out/summary.md"
: >"$summary"

# The name cargo gives the target of a file in tests/ (a dot cannot be in it).
target_of() {
  local name
  name=$(basename "$1" .rs)
  echo "${name//./-}"
}

if [ $# -eq 0 ]; then
  targets="lib bins examples"
  for file in tests/*.rs; do targets="$targets $(target_of "$file")"; done
elif [ "$*" = racing ]; then
  # The unit tests of the crate race six writers of one manifest. A proof that
  # starts processes or threads says so in its own file or takes in the project
  # of tests/supervised/.
  targets=lib
  for file in tests/*.rs; do
    if grep -qE 'Command::new|thread::(spawn|scope)|supervised/project\.rs' "$file"; then
      targets="$targets $(target_of "$file")"
    fi
  done
else
  targets="$*"
fi

# Stop a run that takes too long, with every process it started.
stop_tree() {
  if [ -r "/proc/$1/winpid" ]; then
    taskkill //F //T //PID "$(cat "/proc/$1/winpid")"
  else
    kill -TERM -- "-$1"
    sleep 2
    kill -KILL -- "-$1"
  fi
}

# limited <log> <command...>: the command's exit code, or 124 when it was stopped.
# It runs in a process group of its own (set -m).
limited() {
  local log=$1 pid began=$SECONDS
  shift
  set -m
  "$@" >"$log" 2>&1 </dev/null &
  pid=$!
  set +m
  while kill -0 "$pid" 2>/dev/null; do
    if [ $((SECONDS - began)) -ge "$limit" ]; then
      {
        echo
        echo "run-targets: STOPPED: still running after $limit s"
        stop_tree "$pid"
      } >>"$log" 2>&1
      wait "$pid" 2>/dev/null
      return 124
    fi
    sleep 0.2
  done
  wait "$pid"
}

# The whole output into the job's log. A test may print what looks like a
# command to GitHub; between these two lines nothing is one.
show() {
  local token="stop-$$-$RANDOM$RANDOM"
  echo "::group::$2"
  echo "::stop-commands::$token"
  cat "$1"
  echo
  echo "::$token::"
  echo "::endgroup::"
}

# A log as lines of bytes: a child's output need not be text.
text_of() {
  LC_ALL=C tr -d '\r' <"$1"
}

# What a run said last, for the table.
last_word() {
  text_of "$1" | LC_ALL=C grep -v -e '^[[:space:]]*$' -e '^error: test failed' | tail -n 1 |
    LC_ALL=C cut -c 1-160 | LC_ALL=C sed 's/|/\\|/g'
}

# The lines of a failed run that name what failed.
named() {
  text_of "$1" |
    LC_ALL=C grep -nE '\.\.\. FAILED|^thread .* panicked at|FAILURE: |^FAIL |FAILED |error\[E|STOPPED' |
    LC_ALL=C cut -c 1-240 | head -n 20
}

echo "the build"
if ! limited "$out/build.txt" cargo test --all-targets --no-run; then
  show "$out/build.txt" "the build failed"
  echo "The build failed: build.txt." >>"$summary"
  [ -n "${GITHUB_STEP_SUMMARY:-}" ] && cat "$summary" >>"$GITHUB_STEP_SUMMARY"
  exit 1
fi

failed=0
details=""
if [ "$times" -eq 1 ]; then
  printf '| target | result | exit code | seconds | its last line |\n| --- | --- | --- | --- | --- |\n' >>"$summary"
else
  printf '| target | passed | the runs that failed (exit code) | longest, seconds |\n| --- | --- | --- | --- |\n' >>"$summary"
fi

for target in $targets; do
  case $target in
    lib | bins | examples | doc) select="--$target" ;;
    *) select="--test=$target" ;;
  esac
  passed=0 ran=0 bad="" longest=0
  for run in $(seq 1 "$times"); do
    if [ "$times" -eq 1 ]; then name=$target; else name=$(printf '%s.%02d' "$target" "$run"); fi
    log="$out/$name.txt"
    GCT_TEST_KEEP=$(native "$out/kept/$name")
    export GCT_TEST_KEEP
    echo "$name starts"
    began=$SECONDS
    limited "$log" cargo test "$select"
    code=$?
    took=$((SECONDS - began))
    ran=$((ran + 1))
    [ "$took" -gt "$longest" ] && longest=$took
    if [ "$code" -eq 0 ]; then
      passed=$((passed + 1))
      echo "$name passed in $took s"
    else
      failed=$((failed + 1))
      bad="$bad $name ($code)"
      show "$log" "$name FAILED with exit code $code after $took s"
      details="$details
$name failed with exit code $code:

\`\`\`
$(named "$log")
\`\`\`
"
      # A target that hangs once would hang again: say so and go on.
      [ "$code" -eq 124 ] && break
    fi
  done
  if [ "$times" -eq 1 ]; then
    if [ "$code" -eq 0 ]; then result=passed; else result="**FAILED**"; fi
    echo "| $target | $result | $code | $took | $(last_word "$log") |" >>"$summary"
  else
    [ "$ran" -lt "$times" ] && bad="$bad; stopped, $((times - ran)) not run"
    echo "| $target | $passed of $times | ${bad:-none} | $longest |" >>"$summary"
  fi
done

echo "$details" >>"$summary"
rmdir "$out/kept" 2>/dev/null
[ -n "${GITHUB_STEP_SUMMARY:-}" ] && cat "$summary" >>"$GITHUB_STEP_SUMMARY"
echo
cat "$summary"
if [ "$failed" -gt 0 ]; then
  echo "$failed run(s) failed"
  exit 1
fi
echo "every run passed"
