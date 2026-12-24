Feature: How a refusal arrives
  A refusal at definition stops the test file at the fault and turns the run
  red on every runtime, even where the runtime would swallow an error raised
  after the file registered a test. Each refusal 0.13.0 adds carries a short
  fixed name that tools and documents can refer to.

  @D9
  Scenario Outline: A refused definition makes the run red on <runtime>
    Given a test file for the JavaScript runner that registers a test of its own
    And then defines a pattern carrying the global flag, `/^the counter is (\d+)$/g`, followed by a pattern for "I add" followed by a number, `/^I add (\d+)$/`
    When the suite runs on <runtime>
    Then on <runtime> the system receives a failure code from the process
    And the step author sees the refusal raised at the point of the fault
    And the run shows the refusal, with its name and its place
    And the pattern `/^I add (\d+)$/` is never defined, since the file does not load past the refused definition
    And nothing of the test file after the refused definition runs

    Examples:
      | runtime |
      | Node    |
      | Bun     |
      | Deno    |
      | vitest  |

  @D9
  Scenario Outline: A refused definition in a file that registered no test first makes the run red on <runtime>
    Given a test file for the JavaScript runner that registers no test of its own before its definitions
    And it defines a pattern carrying the global flag, `/^the counter is (\d+)$/g`, followed by a pattern for "I add" followed by a number, `/^I add (\d+)$/`
    When the suite runs on <runtime>
    Then on <runtime> the system receives a failure code from the process
    And the step author sees the refusal raised at the point of the fault
    And the run shows the refusal, with its name and its place
    And the pattern `/^I add (\d+)$/` is never defined, since the file does not load past the refused definition
    And nothing of the test file after the refused definition runs

    Examples:
      | runtime |
      | Node    |
      | Bun     |
      | Deno    |
      | vitest  |

  @D71
  Scenario Outline: A refusal added in 0.13.0 carries its short fixed name: <refusal>
    Given a suite for <runner> that holds <refusal>
    When the suite runs
    Then the step author sees the refusal's short fixed name in its message
    And a reader of the upgrade section of the release notes finds that same name beside that refusal

    Examples:
      | runner                | refusal                                                                    |
      | either runner         | a pattern not written in the whole-sentence form                           |
      | the Rust runner       | a pattern whose marker for ignoring case comes before the ^                |
      | the JavaScript runner | a pattern carrying the global flag                                         |
      | the JavaScript runner | a handler whose parameters cannot be read                                  |
      | the JavaScript runner | a step defined after the runner has looked up a sentence                   |
      | either runner         | a feature file holding an invisible character                              |
      | either runner         | a need tag naming a need the project has not declared                      |
      | the JavaScript runner | a scenario the test file itself skips, with no need tag                    |
      | either runner         | a need declared with no explanation                                        |
      | either runner         | a need whose check raises an error                                         |
      | either runner         | a feature file holding a character that begins a terminal control code     |
      | either runner         | a feature file holding a character that reverses the order of its text     |
      | either runner         | two feature files in one folder that declare the same feature name         |
      | the JavaScript runner | a step that leaves a timer pending when its test file ends                 |
      | the JavaScript runner | a step that starts a worker of a kind the runtime cannot report on         |
      | either runner         | a tag that is nearly a need tag                                            |
      | either runner         | a need declared a second time                                              |
      | either runner         | two scenarios that would share one test name                               |
      | either runner         | a step that ends the process with a success code while a scenario runs     |
      | either runner         | a host said to have every need that lacks one                              |
      | either runner         | a need tag on every scenario, where this host lacks the need               |
      | either runner         | a full run that ends with no manifest in place where one was asked for     |
      | either runner         | a file under a pending file's name that does not carry the runner's mark   |
