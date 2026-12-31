Feature: Runs that end early
  The result a process reports to the system is the verdict of the run. A
  process that something ends with a success code while a scenario is
  running, or after one has failed, is red in both runners, with a line
  saying it ended early. So is one that ends so after a check of the
  runner's own has failed, or before every scenario that was to run and
  every such check has run, where the runner can tell. A selection in which
  no scenario ran is red also when something ends the process with a success
  code before the runner has said so, where the runner can tell. A clean run
  is one in which at least one scenario was to run, every scenario that was
  to run has run and passed, and every check of the runner's own that the
  selection lets run has passed. A clean run, with any manifest it asked for
  in its place, that something then ends with a success code stays green, in both
  runners, unless another cause had already made it red. On vitest and, for a whole run, through the check on Bun, it is red.
  The Rust runner catches an early exit by running its tests as a supervised
  copy, and a copy that cannot start, or is killed, is red.

  @D17
  Scenario: A run whose scenarios all pass and that ends by itself reports success to the system
    Given a suite of 3 scenarios that all pass
    When every scenario reaches its end and the process then ends by itself
    Then the system receives a success code from the process

  @D17
  Scenario: A run with a failed scenario that ends by itself reports failure to the system
    Given a suite of 3 scenarios of which "the counter is saved" fails
    When every scenario reaches its end and the process then ends by itself
    Then the system receives a failure code from the process

  @D18
  Scenario: In the JavaScript runner a success exit during a scenario is red and names that scenario
    Given a suite of 3 scenarios for the JavaScript runner in which a step of "the counter is saved" ends the process with the success code 0
    When the suite runs
    Then the system receives a failure code from the process
    And the reader of the verdict sees one line saying the process ended early
    And that line names the scenario "the counter is saved"

  @D18
  Scenario: A success exit after a scenario has failed is red in both runners
    Given a suite in which "the counter is saved" fails and a step of the later scenario "the counter is shown" then ends the process with the success code 0
    When the suite runs in either runner
    Then the system receives a failure code from the process
    And the reader of the verdict sees one line saying the process ended early

  @D18
  Scenario: In the Rust runner a success exit names every scenario that was running
    Given a suite for the Rust runner in which "the counter is saved" and "the counter is shown" are running at once
    And a step of "the counter is saved" ends the process with the success code 0
    When the suite runs
    Then the system receives a failure code from the process
    And the reader of the verdict sees one line saying the process ended early, naming "the counter is saved" and "the counter is shown"

  @D18
  Scenario: A process that ends with failure code 3 keeps that code
    Given a suite in which a step ends the process with the failure code 3
    When the suite runs in either runner
    Then the system receives code 3 from the process

  @D175
  Scenario Outline: A success exit after one scenario has passed and before the others have run is red: <where>
    Given a suite of 3 scenarios in which the test file's own code ends the process with the success code 0 after "the counter is set" has passed and before the others have run
    When the suite runs <where>
    Then the system receives a failure code from the process
    And the reader of the verdict sees one line saying the process ended early, before every scenario had run

    Examples:
      | where                                                        |
      | on Node                                                      |
      | on Bun and the project runs the check that follows the tests |
      | in the Rust runner                                           |

  @D20
  Scenario Outline: The Rust runner's supervised copy stopped from outside is red: <how>
    Given a suite for the Rust runner whose supervised copy is still running its scenarios
    When the copy is stopped by <how> before it finished, on each operating system the Rust runner supports
    Then on each of them the supervising program reports the run as red
    And on each of them the system receives a failure code from the supervising program

    Examples:
      | how                              |
      | an interrupt from the keyboard   |
      | a kill from a job that timed out |
      | the system ending it             |

  @D57
  Scenario: A clean run that the user's own end hook ends with success stays green
    Given a suite of 3 scenarios that all pass
    And any manifest the project asked for is already in its real place
    And the user's own end hook ends the process with the success code 0 after the last scenario
    When the suite runs
    Then the system receives a success code from the process
    And the reader of the verdict sees no line about the exit

  @D177
  Scenario: On Bun through the check a clean run that the user's own end hook ends with success is red, even where no manifest was asked for
    Given a suite of 3 scenarios that all pass
    And the project asked for no manifest
    And the user's own end hook ends the process with the success code 0 after the last scenario
    When the suite runs on Bun and the project runs the check that follows the tests
    Then the system receives a failure code from the process
    And the reader of the verdict sees the check say that this run wrote no report

  @D103
  Scenario: In the Rust runner a clean run that something then ends with success stays green
    Given a suite of 3 scenarios for the Rust runner that all pass
    And any manifest the project asked for is already in its real place
    And after the last scenario and every check of the runner's own have passed, something ends the process with the success code 0
    When the suite runs
    Then the system receives a success code from the process
    And the reader of the verdict sees no line about the exit

  @D59
  Scenario: A Rust run whose supervised copy cannot start is red and says why
    Given a suite for the Rust runner whose supervising program cannot start its supervised copy
    When the suite runs
    Then the system receives a failure code from the process
    And the reader of the verdict sees why the copy could not start
    And no scenario of the suite runs
