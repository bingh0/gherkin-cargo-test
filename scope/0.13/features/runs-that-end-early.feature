Feature: Runs that end early
  The result a process reports to the system is the verdict of the run. A
  process that something ends with a success code while a scenario is
  running, or after one has failed, is red in both runners, with a line
  saying it ended early. A run whose scenarios have all passed and that
  something then ends with a success code stays green, in both runners. The
  Rust runner catches an early exit by running its tests as a supervised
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

  @D103
  Scenario: In the Rust runner a clean run that something then ends with success stays green
    Given a suite of 3 scenarios for the Rust runner that all pass
    And any manifest the project asked for is already in its real place
    And after the last scenario has passed, something ends the process with the success code 0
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
