Feature: The manifest's integrity
  A manifest in its real place is a correct and true account of the full run
  that placed it. A runner call whose own account is red when it comes to
  place its manifest places it only if a row of it reads failed; if none
  does, the earlier one stays. No run ever deletes one. On Bun, where the runner
  cannot see from inside a failure that did not come through a step, the
  manifest waits under a temporary name until a check that runs after the
  tests compares it with how Bun ended and with Bun's own report file. That
  report file is the check's own, kept outside the project and removed,
  unless the project's own Bun configuration already names one.

  @D21
  Scenario Outline: An older manifest survives a run in which <what happens>
    Given a manifest from an earlier full run is on disk
    And a run in which <what happens>
    When the run ends
    Then a reader of the manifest finds the earlier manifest byte-for-byte as it was

    Examples:
      | what happens                                                                               |
      | a pattern of the step code is not written in the whole-sentence form                       |
      | a pattern of the step code, in the JavaScript runner, carries the global flag              |
      | a handler of the step code, in the JavaScript runner, has parameters that cannot be read   |
      | a step, in the JavaScript runner, is defined after the runner has looked up a sentence     |
      | a feature file holds an invisible character, the line separator `U+2028`                   |
      | a feature file holds a character that begins a terminal control code                       |
      | two feature files in one folder declare the same feature name                              |
      | a need tag names a need the project has not declared                                       |
      | a need is declared with no explanation                                                     |
      | the check of a declared need raises an error                                               |
      | the test file itself, in the JavaScript runner, skips a scenario that carries no need tag  |
      | something ends the process with a success code while "the counter is saved" is running     |
      | a step, in the JavaScript runner, leaves a timer pending when its test file ends           |
      | a step, in the JavaScript runner, starts a worker of a kind the runtime cannot report on   |
      | the process is killed while "the counter is saved" is running                              |

  @D27 @D82
  Scenario: Before the check has run, the manifest of a Bun run is not in its real place
    Given a manifest from an earlier full run is on disk
    And a full run on Bun in which every scenario passes
    When the tests have ended and the check that follows them has not yet run
    Then a reader of the manifest finds the earlier manifest unchanged in the real place
    And the manifest of this run exists only under the temporary name
    And a reader of that temporary manifest finds a mark saying it is the runner's, the id of its run and a `SHA-256` of its rows

  @D82
  Scenario: On Bun the check moves the manifest into place when everything agrees
    Given a full run on Bun in which every scenario passes
    And the Bun process ended with a success code and Bun's own report file shows no failure
    When the project runs the check that follows the tests
    Then a reader of the manifest finds the manifest of this run in its real place
    And that manifest is byte-for-byte what Node writes for the same results
    And a reader of the project's folders finds no temporary manifest of this run left behind

  @D82
  Scenario: On Bun the check moves a manifest that records a failure into place when Bun agrees with it
    Given a full run on Bun in which the scenario "the counter is saved" fails at a step and every other scenario passes
    And the Bun process ended with a failure code and Bun's own report file shows a failure for that scenario and for no other
    When the project runs the check that follows the tests
    Then a reader of the manifest finds the manifest of this run in its real place, with "the counter is saved" recorded as failed
    And the system receives a failure code from the check

  @D83 @D129
  Scenario Outline: On Bun the check puts no manifest in place when the manifest disagrees with <source>
    Given a manifest from an earlier full run is on disk
    And a full run on Bun whose manifest under the temporary name has every row passed
    And <disagreement>
    When the project runs the check that follows the tests
    Then a reader of the manifest finds the earlier manifest unchanged in the real place
    And the check says what disagreed
    And the system receives a failure code from the check

    Examples:
      | source                    | disagreement                                                                  |
      | how the Bun process ended | the Bun process ended with a failure code                                     |
      | Bun's own report file     | Bun's own report file shows a failure for the scenario "the counter is saved" |

  @D118
  Scenario: On Bun the check's own report file is kept outside the project's folders while the check runs
    Given the project's own Bun configuration names no report file
    And a full run on Bun in which every scenario passes
    When the project runs the check that follows the tests
    Then while the check runs, a reader of the project's folders finds no report file from Bun
    And a reader of the manifest finds the manifest of this run in its real place

  @D118
  Scenario: On Bun the check removes its own report file once it has read it
    Given the project's own Bun configuration names no report file
    And a full run on Bun in which every scenario passes
    When the check that follows the tests has ended
    Then no report file that the check had Bun write for this run remains, inside the project's folders or outside them

  @D118 @D129
  Scenario: On Bun the check reads the report file the project's own configuration names, where it is
    Given a manifest from an earlier full run is on disk
    And the project's own Bun configuration names the report file "reports/bun-report"
    And a full run on Bun whose manifest under the temporary name has every row passed
    And the report Bun wrote for this run at "reports/bun-report" shows a failure for the scenario "the counter is saved"
    When the project runs the check that follows the tests
    Then a reader of the manifest finds the earlier manifest unchanged in the real place
    And the check says what disagreed
    And the system receives a failure code from the check

  @D118
  Scenario: On Bun the check leaves the report file the project's own configuration names
    Given the project's own Bun configuration names the report file "reports/bun-report"
    And a full run on Bun in which every scenario passes
    When the check that follows the tests has ended
    Then a reader of the project's folders finds "reports/bun-report" byte-for-byte as Bun wrote it for this run

  @D118 @D129 @D131
  Scenario Outline: On Bun the check refuses when it cannot show that what it reads belongs to the run it started: <case>
    Given a manifest from an earlier full run is on disk
    And the project's own Bun configuration names the report file "reports/bun-report"
    And a full run on Bun, started by the check, in which every scenario passes
    And <what the check finds>
    When the check that follows the tests reads the report file and the temporary manifest
    Then the check refuses, saying <what it says>
    And a reader of the manifest finds the earlier manifest unchanged in the real place
    And the system receives a failure code from the check, although every scenario passed
    And the reader of the check's message finds how to put it right

    Examples:
      | case                         | what the check finds                                                                                  | what it says                                                        |
      | the report did not change    | the file at "reports/bun-report" has the same `SHA-256` as it had before the check started Bun        | that "reports/bun-report" was not written by this run               |
      | no report was written        | nothing is at "reports/bun-report", as before the check started Bun                                   | that this run wrote no report at "reports/bun-report"               |
      | the scenarios do not match   | the report lists a scenario "the ledger is closed" that the temporary manifest does not hold          | that the report and the temporary manifest list different scenarios |
      | another run's manifest       | the temporary manifest carries a run id other than the one the check handed to the runner             | that the temporary manifest belongs to another run                  |

  @D134
  Scenario Outline: A full run that ends with no manifest of its own in place is red when the project asked for one: <runner>
    Given a project that asked for a manifest, with a manifest from an earlier full run on disk
    And a suite for <runner> in which every scenario passes
    And something ends the process with the success code 0 after the last scenario and before the manifest of this run is in its real place
    When the run ends
    Then the system receives a failure code from the process
    And the reader of the verdict sees the run say that it ended before its manifest was placed
    And a reader of the manifest finds the earlier manifest unchanged in the real place

    Examples:
      | runner                          |
      | the JavaScript runner on vitest |
      | the Rust runner                 |

  @D134
  Scenario: A run that is not a full run places no manifest and stays green
    Given a project that asked for a manifest, with a manifest from an earlier full run on disk
    And every scenario of the suite passes
    When a run with a name filter that matches only "the counter is saved" ends
    Then the system receives a success code from the process
    And a reader of the manifest finds the earlier manifest unchanged in the real place

  @D130
  Scenario: On Bun a full run started without the check is red when the project asked for a manifest
    Given a project that asked for a manifest, with a manifest from an earlier full run on disk
    And every scenario of the suite passes
    When a full run on Bun is started without the check that follows the tests
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest unchanged in the real place
    And the reader of the verdict sees the run say that on Bun the tests are run through the check, which puts the manifest in place

  @D130
  Scenario: On Bun a project that asked for no manifest runs without the check as before
    Given a project that asked for no manifest
    And every scenario of the suite passes
    When a full run on Bun is started without the check that follows the tests
    Then the system receives a success code from the process
    And the reader of the verdict finds no message about the check

  @D94 @D129
  Scenario Outline: On Bun a disagreement in a run of several <parts> puts no manifest of that run in place
    Given a manifest from an earlier full run is on disk
    And a full run on Bun over <first> and <second>
    And work left by <first> fails while <second> runs, and Bun fails a scenario of <second>
    When the project runs the check that follows the tests
    Then a reader of the manifest finds the earlier manifest unchanged in the real place, with no row of this run in it, for <first> or for <second>
    And the system receives a failure code from the check

    Examples:
      | parts           | first                          | second                        |
      | test files      | the test file "counter.test.js" | the test file "ledger.test.js" |
      | feature folders | the feature folder "counter"    | the feature folder "ledger"    |

  @D91
  Scenario Outline: A run that <ended> leaves nothing in the project but its manifest
    Given a manifest from an earlier full run is on disk
    And a run of either runner that <ended>
    When the run has ended and no later run has started
    Then a reader of the project's folders finds nothing the run wrote except the manifest in its real place and, where no check has yet placed it, one temporary manifest beside it

    Examples:
      | ended                               |
      | finished with every scenario passed |
      | finished with one scenario failed   |

  @D132
  Scenario: The temporary manifest of one manifest has the same name on every run
    Given a manifest from an earlier full run is on disk
    And two full runs on Bun of the same feature folder, one after the other, neither followed by a successful check
    When a reader looks in the project's folders after each run
    Then the reader finds, after each run, the manifest in its real place and one temporary manifest beside it, under the same name both times

  @D132
  Scenario: The temporary manifests of two manifests have different names
    Given a project whose feature folders "counter" and "ledger" each ask for a manifest of their own
    When a full run on Bun of both folders has ended and no check has yet placed either manifest
    Then a reader of the project's folders finds two temporary manifests, each beside its own manifest's place, under different names

  @D132
  Scenario Outline: A temporary manifest stays as a record after <what happened>, until the next run replaces it
    Given a full run on Bun in which "the counter is saved" was running or had run
    And <what happened>
    When a reader looks in the project's folders before any later run starts
    Then the reader finds that run's temporary manifest still there, carrying the id of that run

    Examples:
      | what happened                                   |
      | the check refused to place the manifest         |
      | the process was killed before the check ran     |

  @D132
  Scenario: A later run replaces the temporary manifest an earlier run left
    Given an earlier run on Bun was killed and left its temporary manifest behind
    When a later run on Bun of the same feature folder has ended
    Then a reader of the project's folders finds one temporary manifest for that manifest, carrying the id of the later run and no row of the earlier one

  @D91
  Scenario: After a killed run of the Rust runner, a later run that ends early names only its own scenarios
    Given an earlier run of the Rust runner was killed while "the counter is saved" was running
    And in a later run in the same project something ends the process with a success code while "the ledger is closed" is running
    When the later run ends
    Then the reader of the verdict sees the later run name "the ledger is closed" as the scenario that was running
    And the reader of the verdict finds no mention of "the counter is saved"
    And a reader of the project's folders finds nothing that the earlier run's supervisor wrote

  @D132 @D172
  Scenario: A later run clears only temporary files of its own
    Given the project keeps a file of its own, "scratch.tmp", in its folder
    And an earlier run was killed more than a minute ago and left a temporary file of its own behind
    When a later run starts in the same project
    Then a reader of the project's folders finds "scratch.tmp" byte-for-byte as it was
    And the reader finds no temporary file that the earlier run left

  @D172
  Scenario: A later run leaves another run's young temporary file in place
    Given another run of the same project wrote a temporary file of its own a moment ago and has not yet moved it into place
    When a later run starts in the same project
    Then a reader of the project's folders finds that temporary file byte-for-byte as it was

  @D132
  Scenario: A file under the temporary manifest's name that is not the runner's is never touched
    Given a file sits under the name of a temporary manifest and does not carry the runner's mark
    When a run that asks for that manifest starts
    Then the run refuses, saying that the file under that name is not the runner's and naming the file
    And a reader of the project's folders finds that file byte-for-byte as it was
