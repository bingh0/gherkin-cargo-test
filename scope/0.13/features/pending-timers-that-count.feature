Feature: Which pending timers count when a test file ends
  Ruled during the build, before pending timers were built: the run is judged
  on every runtime when the scenarios of the test file have ended, so a
  leftover timer is red on Node although Node waits for it; a timer the
  runtime is told not to wait for counts like any other; a time limit the
  runtime keeps for the author does not count; and a timer made through a
  copy of a timer function taken before the runner loaded is red where the
  runtime itself can show it.

  @D155
  Scenario Outline: On <runtime> a timer the runtime drops at the end of the test file is reported as one whose failures cannot be seen
    Given every scenario of the test file passes
    And a step of "the counter is saved" sets a timer to fire after 60 seconds
    When the test file ends on <runtime>
    Then the system receives a failure code from the process
    And the reader of the verdict sees one report line saying timers are still pending and their failures cannot be seen
    And that line says "set while this scenario was running" and names "the counter is saved"

    Examples:
      | runtime                  |
      | Deno                     |
      | Bun                      |
      | vitest                   |
      | Node told to end at once |

  @D155
  Scenario: On Node a timer that Node waits for is red and is reported as work the run left behind
    Given a manifest from an earlier full run is on disk
    And every scenario of the test file passes
    And a step of "the counter is saved" sets a timer that keeps the process alive and fires after 2 seconds without failing
    When the test file ends on Node
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it
    And the reader of the verdict sees one report line saying timers were still pending when the scenarios ended and the run left work behind
    And that line never says that their failures cannot be seen
    And that line says "set while this scenario was running" and names "the counter is saved"

  @D156
  Scenario Outline: On <runtime> a pending timer the runtime was told not to wait for turns the run red and leaves no manifest
    Given a manifest from an earlier full run is on disk
    And every scenario of the test file passes
    And a step of "the counter is saved" sets a timer to fire after 60 seconds and tells the runtime not to keep the process alive for it
    When the test file ends on <runtime>
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it
    And the reader of the verdict sees the run say it is red because a timer was still pending when the test file ended
    And that line says "set while this scenario was running" and names "the counter is saved"

    Examples:
      | runtime |
      | Node    |
      | Deno    |
      | Bun     |
      | vitest  |

  @D157
  Scenario Outline: On <runtime> <limit> that is still pending when the test file ends does not turn the run red
    Given every scenario of the test file passes
    And a step of "the counter is saved" sets <limit> of 60 seconds on work that finishes at once
    When the test file ends on <runtime>
    Then the system receives a success code from the process
    And a reader of the manifest finds the manifest of this run in place
    And the reader of the verdict sees no line about pending timers

    Examples:
      | runtime | limit                             |
      | Node    | the time limit of an abort signal |
      | Deno    | the time limit of an abort signal |
      | Bun     | the time limit of an abort signal |
      | vitest  | the time limit of an abort signal |
      | Node    | the time limit of a socket        |
      | Deno    | the time limit of a socket        |
      | Bun     | the time limit of a socket        |
      | vitest  | the time limit of a socket        |
      | Node    | the time limit of a child process |
      | Deno    | the time limit of a child process |
      | Bun     | the time limit of a child process |
      | vitest  | the time limit of a child process |

  @D158
  Scenario Outline: On <runtime> a pending timer made through a copy of the timer function taken before the runner loaded turns the run red
    Given a manifest from an earlier full run is on disk
    And every scenario of the test file passes
    And a module loaded before the runner kept its own copy of the timer function
    And a step of "the counter is saved" sets a timer through that copy, to fire after 60 seconds, keeping the process alive
    When the test file ends on <runtime>
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it
    And the reader of the verdict sees one report line saying a timer is still pending and the runner cannot say which scenario was running when it was set

    Examples:
      | runtime |
      | Node    |
      | Deno    |
      | vitest  |
