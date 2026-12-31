Feature: Failures that did not come through a step
  The verdict covers what a step returned or awaited, and the process's exit.
  A failure that did not come through a step turns the run red where the
  runtime lets the runner see it, and the manifest of that run is withheld
  rather than guessed. A run with evidence that it is not completely green
  or not done is red and writes no manifest: a timer still pending when a
  test file ends, or a worker started by a step of a kind the runtime cannot
  report on. The message says what the evidence is; finding the cause is
  the author's.

  @D28
  Scenario: A failure that lands while a scenario is still running withholds the manifest
    Given a manifest from an earlier full run is on disk
    And a step of "the counter is saved" starts work it does not await, and that work fails while "the counter is saved" is still running
    When the suite runs on Node, on Deno, and on vitest with its reporter
    Then on each of them the system receives a failure code from the process
    And on each of them the run prints one line saying the manifest was withheld and why
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it

  @D28
  Scenario: A failure that lands outside every scenario withholds the manifest
    Given a manifest from an earlier full run is on disk
    And a step starts work it does not await, and that work fails after every scenario has ended
    When the suite runs on Node, on Deno, and on vitest with its reporter
    Then on each of them the system receives a failure code from the process
    And on each of them the run prints one line saying the manifest was withheld and why
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it

  @D29
  Scenario: A timer that fails while a later scenario runs turns the run red on Deno as on the other runtimes
    Given a step of "the counter is saved" sets a timer whose code fails
    And the timer fires while "the counter is shown" is running
    When the suite runs on Node, Bun, Deno and vitest
    Then on each of them the system receives a failure code from the process
    And on Deno the reader of the verdict sees one line saying a failure outside every scenario was seen while "the counter is shown" ran

  @D30
  Scenario: On vitest a scenario that needed a retry leaves no manifest
    Given a manifest from an earlier full run is on disk
    And vitest's retry setting is on
    And "the counter is saved", the last scenario of its file, fails once and vitest runs it a second time
    When the suite runs on vitest
    Then the system receives a failure code from the process
    And the reader of the verdict sees the run say it was refused because a scenario was run a second time
    And a reader of the manifest finds the earlier manifest unchanged

  @D30
  Scenario: On vitest a suite with retries on that never needed one gets its manifest
    Given vitest's retry setting is on
    And every scenario passes the first time
    When the full run ends on vitest
    Then a reader of the manifest finds the manifest of this run, with every row passed

  @D84
  Scenario: On Deno a failing browser-kind worker that nobody listens to turns the run red
    Given a step starts a worker of the browser kind whose code fails
    And nothing listens for that worker's failure
    When the suite runs on Deno
    Then on Deno the system receives a failure code from the process

  @D84
  Scenario: A worker the author listens to without marking the failure as handled is red on Deno and green on Node
    Given a step starts a worker of the browser kind whose code fails
    And the author's own code listens to the worker without marking the failure as handled
    When the suite runs on Node and on Deno
    Then on Deno the system receives a failure code from the process
    And on Node the system receives a success code from the process
    And the step author sees, on Deno, a message saying to mark the failure as handled

  @D84 @D107 @D117
  Scenario Outline: On Deno a step that starts a Node-kind worker turns the run red and leaves no manifest, when the worker's code <ends>
    Given a manifest from an earlier full run is on disk
    And every scenario of the suite passes
    And a step of "the counter is saved" starts a worker of the Node kind whose code <ends>
    When the suite runs on Deno
    Then on Deno the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it
    And the reader of the verdict sees the run say it is red because a step started a worker of the Node kind, whose failures Deno cannot report
    And the step author sees the two ways out: a kind of worker Deno does report on, or a host need on the scenario

    Examples:
      | ends                    |
      | fails                   |
      | finishes without error  |

  @D97 @D107 @D117
  Scenario Outline: On Bun a step that starts a browser-kind worker turns the run red and leaves no manifest, when the worker's code <ends>
    Given a manifest from an earlier full run is on disk
    And every scenario of the suite passes
    And a step of "the counter is saved" starts a worker of the browser kind whose code <ends>
    When the suite runs on Bun and the project runs the check that follows the tests
    Then on Bun the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged in the real place, with no row of this run in it
    And the reader of the verdict sees the run say it is red because a step started a worker of the browser kind, whose failures Bun cannot report
    And the step author sees the two ways out: a kind of worker Bun does report on, or a host need on the scenario

    Examples:
      | ends                    |
      | fails                   |
      | finishes without error  |

  @D107 @D117
  Scenario Outline: A timer still pending when a test file ends turns the run red and leaves no manifest: a timer set by <setter>
    Given a manifest from an earlier full run is on disk
    And every scenario of the test file passes
    And <setter> sets a timer to fire after 60 seconds <while>
    When the test file ends
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged, with no row of this run in it
    And the reader of the verdict sees the run say it is red because a timer was still pending when the test file ended

    Examples:
      | setter                                          | while                                                |
      | a step of "the counter is saved"                | while "the counter is saved" runs                    |
      | a cleanup that "the counter is saved" deferred  | as "the counter is saved" ends                       |
      | work that "the counter is saved" left unawaited | while the later scenario "the counter is shown" runs |

  @D67
  Scenario: A test file that ends with a timer still pending does not wait for it and names the scenario running when it was set
    Given a step of "the counter is saved" sets a timer to fire after 60 seconds
    When the test file ends
    Then the test file ends before the timer fires
    And the reader of the verdict sees one report line at the end of that test file saying timers are still pending and their failures cannot be seen
    And that line says "set while this scenario was running" and names "the counter is saved"
    And that line never says "set by"
    And the reader of the verdict finds that line in the same message that says the run is red because a timer was still pending

  @D67
  Scenario: A pending-timers line names every scenario that was running when its timers were set
    Given a step of "the counter is saved" and a step of "the counter is shown" each set a timer to fire after 60 seconds
    When the test file ends
    Then the reader of the verdict sees one report line at the end of that test file naming both "the counter is saved" and "the counter is shown" as scenarios running when the pending timers were set

  @D67
  Scenario: A timer set by leftover work of an earlier scenario is named by the scenario that was running
    Given a step of "the counter is saved" starts work it does not await
    And that work sets a timer to fire after 60 seconds while the later scenario "the counter is shown" is running
    When the test file ends
    Then the reader of the verdict sees the line say "set while this scenario was running" and name "the counter is shown"
    And that line never says "set by"

  @D43
  Scenario: Steps that return or await all their work get one verdict on every runtime
    Given one suite of feature files and step code whose steps return or await everything they start
    When the suite runs under Node, Bun, Deno and vitest
    Then every runtime reports the same verdict for every scenario
    And a reader of the JavaScript runner's README finds each known difference between runtimes listed by name
