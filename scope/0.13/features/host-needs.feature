Feature: Declaring what a scenario needs of a host
  A scenario that cannot run on some hosts carries a tag naming what it needs
  of a host. The project declares each need once, with one sentence
  explaining it and the check that decides whether this host has it. The tag
  and the declaration are the one source of truth: a need used must be
  declared, a need declared must be used, and the step code of a scenario
  this host cannot run must still be in place. Both runners give the tag the
  same meaning.

  @D35
  Scenario: A need tag and its declaration decide which scenarios this host cannot run
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox"
    And the scenario "the counter is saved" carries no need tag
    When the suite runs on this host
    Then the run reports "a sandboxed run is confined" as not run on this host, giving "sandbox" as the reason
    And the run shows "the counter is saved" running and passing

  @D36 @D119
  Scenario: A need tag naming a need the project has not declared turns the run red and names the tag's place
    Given the scenario "a sandboxed run is confined" in "sandbox.feature" carries, on line 3, a tag naming the need "sandbox"
    And the project declares no need "sandbox"
    When the suite runs
    Then the system receives a failure code from the process
    And the run names "sandbox" as a need used in a feature file and not declared by the project
    And the message names "sandbox.feature", line 3

  @D36 @D119
  Scenario: A declared need that no scenario's tag names turns the run red and names the declaration's place
    Given the project declares the need "administrator" once, at line 8 of its file "needs.js", with its explanation and its check
    And no scenario carries a tag naming "administrator"
    When a full run of the suite ends
    Then the system receives a failure code from the process
    And the run names "administrator" as a need declared by the project and used by no feature file
    And the message names "needs.js", line 8

  @D139
  Scenario Outline: A run that is not a full run is never red for a declared need its own scenarios do not use: <run>
    Given the project declares the need "administrator" once, with its explanation and its check
    And the only scenario whose tag names "administrator" is "an elevated run is refused", in the feature that "elevated.test.js" runs
    And every scenario of the feature that "counter.test.js" runs passes and none of them names "administrator"
    When <run> ends
    Then the system receives a success code from the process
    And the reader of the verdict finds no message about "administrator"

    Examples:
      | run                                                                  |
      | a run of the test file "counter.test.js" alone                       |
      | a run with a name filter that matches only "the counter is saved"    |

  @D141
  Scenario: A need tag is written as the fixed opening and the need's name
    Given the project declares the need "sandbox-tool" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries the tag "@needs:sandbox-tool"
    When the suite runs on this host
    Then the run reports "a sandboxed run is confined" as not run on this host, giving "sandbox-tool" as the reason

  @D141
  Scenario Outline: A tag that is nearly a need tag is refused: <tag>
    Given the project declares the need "sandbox" once, with its explanation and its check
    And the scenario "a sandboxed run is confined" in "sandbox.feature" carries, on line 3, the tag "<tag>"
    When the suite runs in either runner
    Then the author sees a refusal that names "<tag>" and says how a need tag is written
    And the refusal names "sandbox.feature", line 3
    And no scenario from "sandbox.feature" runs

    Examples:
      | tag            |
      | @need:sandbox  |
      | @Needs:sandbox |
      | @needs:Sandbox |
      | @needs:        |
      | @needs=sandbox |
      | @needs         |

  @D144
  Scenario Outline: A word on a tag line that is nearly a need tag is refused: <line>
    Given the project declares the need "sandbox" once, with its explanation and its check
    And the scenario "a sandboxed run is confined" in "sandbox.feature" has, on line 3, the tag line "<line>"
    When the suite runs in either runner
    Then the author sees a refusal that names "<part>" and says how a need tag is written
    And the refusal names "sandbox.feature", line 3
    And no scenario from "sandbox.feature" runs

    Examples:
      | line                    | part              |
      | @needs:sandbox windows  | windows           |
      | @smoke needs:sandbox    | needs:sandbox     |
      | @needs-sandbox          | @needs-sandbox    |
      | @requires:sandbox       | @requires:sandbox |

  @D144
  Scenario: An ordinary tag that begins like a need tag is left alone in a project that declares no need
    Given a project that declares no need and whose feature files carry no need tag
    And the scenario "the counter is saved" carries the tag "@needs-review"
    And every scenario of the suite passes
    When the suite runs in either runner
    Then the system receives a success code from the process
    And the reader of the verdict finds no message about needs

  @D41
  Scenario: The need's explanation is printed beside each scenario this host cannot run
    Given the project declares the need "sandbox" once, with the explanation "These scenarios start a sandbox, and this host cannot make one." and its check, which answers no on this host
    And the scenarios "a sandboxed run is confined" and "a sandboxed run cannot write home" each carry a tag naming "sandbox"
    When the suite runs on this host
    Then the reader of the verdict sees each of the two scenarios reported by name as not run on this host
    And beside each of them the reader sees "sandbox" and "These scenarios start a sandbox, and this host cannot make one."

  @D42 @D119
  Scenario Outline: A need declared with <explanation> is refused, naming the declaration's place
    Given the project declares the need "sandbox", at line 8 of its file "needs.js", with <explanation> and its check
    And the scenario "a sandboxed run is confined" carries a tag naming "sandbox"
    When the suite runs
    Then the project's author sees a refusal naming "sandbox" and saying a need must be explained in a sentence
    And the refusal names "needs.js", line 8

    Examples:
      | explanation                        |
      | no explanation                     |
      | the one-word explanation "sandbox" |

  @D38
  Scenario: A sentence with no step code in a scenario this host cannot run turns the run red
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox"
    And its sentence "the sandbox refuses the write" has no step code
    When the suite runs on this host
    Then the system receives a failure code from the process
    And the run names "the sandbox refuses the write" as a sentence with no step code

  @D38
  Scenario: Step code used only by a scenario this host cannot run counts as used
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox"
    And the pattern for its sentence "the sandbox refuses the write", `/^the sandbox refuses the write$/`, is used by that scenario only
    And the scenario "the counter is saved" carries no need tag and passes
    When the suite runs on this host
    Then the system receives a success code from the process
    And the run does not name `/^the sandbox refuses the write$/` as a definition no scenario uses

  @D49
  Scenario: A need tag on a feature reaches every scenario in the file
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the feature "Sandboxed runs" carries a tag naming the need "sandbox" and holds 3 scenarios
    When the suite runs on this host
    Then the run reports all 3 scenarios of "Sandboxed runs" as not run on this host

  @D49
  Scenario: A need tag on a scenario outline reaches every row
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And a scenario outline with a three-row examples table carries a tag naming the need "sandbox"
    When the suite runs on this host
    Then the run reports all 3 rows of the outline as not run on this host

  @D49
  Scenario: A scenario naming several needs is not run when the host lacks any, and every lacking need is named
    Given the project declares the needs "sandbox", "administrator" and "windows", each once, with its explanation and its check
    And the scenario "an elevated sandbox run is confined" carries tags naming "sandbox", "administrator" and "windows"
    And this host has "sandbox" and lacks "administrator" and "windows"
    When the suite runs on this host
    Then the run reports "an elevated sandbox run is confined" as not run on this host
    And the run names "administrator" and "windows" as the needs this host lacks, and not "sandbox"

  @D50 @D119
  Scenario Outline: A need turns the run red when <fault>, and the run names <where>
    Given the project declares the need "sandbox" at line 8 of its file "needs.js", with its explanation and its check
    And the scenario "a sandboxed run is confined" carries a tag naming "sandbox"
    And <fault>
    When the suite runs
    Then the system receives a failure code from the process
    And the run names "sandbox"
    And the message names <where>
    And the run neither runs "a sandboxed run is confined" nor reports it as not run on this host

    Examples:
      | fault                                                          | where                                        |
      | the check for "sandbox" raises an error                        | "needs.js", line 8                           |
      | the check for "sandbox" answers "maybe" instead of yes or no   | "needs.js", line 8                           |
      | the project declares "sandbox" a second time, at line 14 of "needs.js" | "needs.js", line 8, and "needs.js", line 14 |

  @D53
  Scenario: On vitest a declared need is judged used for the directory as a whole
    Given a feature directory of 3 feature files on vitest, one test file per feature file
    And the project declares the need "sandbox" for the directory, once, with its explanation and its check
    And only the feature run by the first test file carries a tag naming "sandbox"
    When the full run completes
    Then no test file reports "sandbox" as a need declared and used by no feature file
    And the system receives a success code from the process

  @D53
  Scenario: On vitest a used need is judged declared for the directory as a whole
    Given a feature directory of 3 feature files on vitest, one test file per feature file
    And the project declares the need "sandbox" for the directory, once, with its explanation and its check
    And only the feature run by the third test file carries a tag naming "sandbox"
    When the full run completes
    Then no test file reports "sandbox" as a need used in a feature file and not declared
    And the system receives a success code from the process

  @D40
  Scenario: The Rust runner gives a need tag the same meaning as the JavaScript runner
    Given the same feature files, with the scenario "a sandboxed run is confined" tagged with the need "sandbox", run by each runner
    And each project declares "sandbox" once, with its explanation and its check, which answers no on this host
    When each runner runs the suite on this host
    Then both runners report "a sandboxed run is confined" as not run on this host in the same words
    And a reader of each runner's manifest finds the status "unmet" in the row of "a sandboxed run is confined"

  @D40
  Scenario Outline: The Rust runner applies the host-need rules as the JavaScript runner does: <case>
    Given a suite for the Rust runner in which <world>
    When the suite runs on this host
    Then <outcome>, in the same words as the JavaScript runner

    Examples:
      | case                         | world                                                                                                          | outcome                                                                                              |
      | an undeclared need           | the scenario "a sandboxed run is confined" carries a tag naming "sandbox" and the project declares no need "sandbox" | the system receives a failure code from the process and the run names "sandbox" as used and not declared                                          |
      | an unused need               | the project declares "administrator" with its explanation and its check, and no scenario's tag names it        | the system receives a failure code from the process and the run names "administrator" as declared and not used                                    |
      | a need with no explanation   | the project declares "sandbox" with no explanation, and a scenario's tag names it                              | the project's author sees the declaration refused, naming "sandbox" and saying it must be explained in a sentence |
      | no scenario this host can run | every scenario carries a tag naming "sandbox", declared with its explanation and a check that answers no      | the system receives a failure code from the process and the run names "sandbox" as a need this host lacks                                         |
      | a check that raises an error | the check of the declared need "sandbox" raises an error, and a scenario's tag names it                       | the system receives a failure code from the process and the run names "sandbox"                                                                   |
      | missing step code            | "a sandboxed run is confined" needs "sandbox", which this host lacks, and its sentence "the sandbox refuses the write" has no step code | the system receives a failure code from the process and the run names "the sandbox refuses the write" as a sentence with no step code |
