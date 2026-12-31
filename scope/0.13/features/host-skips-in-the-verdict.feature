Feature: Host skips in the verdict and the manifest
  A scenario this host cannot run is visible in the run and in the manifest,
  under a status of its own, `unmet`, distinct from a scenario tagged to be
  skipped.
  There is one way to skip a scenario on a host: a declared need. A run in
  which nothing ran is never green, and a host the project says has
  everything fails on a need that is false. A project that uses no need tag
  never meets the new status or a message about needs; every other change
  of 0.13.0 reaches it as it reaches any project.

  @D37
  Scenario: The manifest records a scenario this host could not run under a status of its own
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" in "sandbox.feature" carries a tag naming the need "sandbox"
    And the scenario "a reset is skipped" in "sandbox.feature" carries the tag "@skip"
    When a full run ends on this host
    Then a reader of the manifest finds a row for "a sandboxed run is confined" with three fields: the file, the title, and the status "unmet"
    And the row of "a reset is skipped" has the status "skipped"

  @D37
  Scenario: Two hosts that differ in what they have write manifests that differ in those rows only
    Given the project declares the need "sandbox" once, with its explanation and its check
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox"
    And a full run ends on a host that has "sandbox" and another on a host that lacks it
    When a reader compares the two manifests
    Then the reader finds them different only in the row of "a sandboxed run is confined", which has the status "unmet" on the host that lacks "sandbox"

  @D39
  Scenario: A scenario the test file itself skips, with no need tag, turns the run red
    Given a test file for the JavaScript runner that turns the scenario "a sandboxed run is confined" into a skipped test itself
    And no tag on "a sandboxed run is confined" names a need
    When the full run completes
    Then the system receives a failure code from the process
    And the run names "a sandboxed run is confined"
    And the reader of the verdict sees the message say to declare what the scenario needs of a host

  @D110
  Scenario: A run made red by a scenario the test file itself skips writes no manifest and leaves the older one as it is
    Given a manifest from an earlier full run is on disk
    And a test file for the JavaScript runner that turns the scenario "a sandboxed run is confined" into a skipped test itself
    And no tag on "a sandboxed run is confined" names a need
    And every other scenario of the suite passes
    When the full run completes
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest byte-for-byte as it was

  @D110
  Scenario: The runner's own checks of a test file that skips a scenario itself still run
    Given a test file for the JavaScript runner that turns the scenario "a sandboxed run is confined" into a skipped test itself
    And no tag on "a sandboxed run is confined" names a need
    And a feature that test file runs holds the sentence "the counter glows", which has no step code and is listed in no debt register
    When the full run completes
    Then the system receives a failure code from the process
    And the run names "a sandboxed run is confined"
    And the run also names "the counter glows" as a sentence with no step code

  @D48
  Scenario: A run in which this host can run no scenario is red
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And every scenario of the suite carries a tag naming the need "sandbox"
    When the suite runs on this host
    Then the system receives a failure code from the process, as it does when a filter runs nothing
    And the reader of the verdict sees the message name "sandbox" as a need this host lacks

  @D48
  Scenario: A name filter that reaches only scenarios this host cannot run is red
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox"
    And the scenario "the counter is saved" carries no need tag
    When the suite runs with a name filter that matches only "a sandboxed run is confined"
    Then the system receives a failure code from the process
    And the reader of the verdict sees the message name "sandbox" as a need this host lacks

  @D56
  Scenario: A run that ran something and passed is green and still names what this host could not run
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox"
    And the scenarios "the counter is saved" and "the counter is shown" carry no need tag and pass
    When a full run ends on this host
    Then the system receives a success code from the process
    And the reader of the verdict sees "a sandboxed run is confined" reported by name with the need "sandbox"
    And a reader of the manifest finds rows for all three scenarios, the row of "a sandboxed run is confined" with the status "unmet" and the other two with the status "passed"

  @D51
  Scenario Outline: A need tag beside <tag> on a host that lacks the need records a host skip
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox" and the tag "<tag>"
    When a full run ends on this host
    Then the run reports "a sandboxed run is confined" as not run on this host
    And a reader of the manifest finds its row with the status "unmet"

    Examples:
      | tag   |
      | @skip |
      | @todo |

  @D51
  Scenario Outline: On a host that has the need, <tag> beside a need tag acts as it does today
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers yes on this host
    And the scenario "a sandboxed run is confined" carries a tag naming the need "sandbox" and the tag "<tag>"
    And the scenario's steps fail when they run
    When a full run ends on this host
    Then a reader of the manifest finds the row of "a sandboxed run is confined" with the status "<status>"

    Examples:
      | tag   | status  |
      | @skip | skipped |
      | @todo | todo    |

  @D112
  Scenario: A project with no need tag never sees the status for a scenario a host could not run
    Given a project whose feature files carry no need tag
    And one of its scenarios carries the tag "@skip" and the others pass
    When the project's full run ends on 0.13.0
    Then a reader of the manifest finds in every row a status that 0.12.1 also writes, and in no row the status "unmet"
    And the row of the "@skip" scenario reads "skipped"

  @D112
  Scenario: A project with no need tag sees no message about needs
    Given a project whose feature files carry no need tag
    And one of its scenarios carries the tag "@skip" and the others pass
    When the project's full run ends on 0.13.0
    Then the reader of the verdict sees no message about host needs

  @D112
  Scenario: A project with no need tag is refused what 0.13.0 refuses, as any project is
    Given a project whose feature files carry no need tag
    And one of its feature files holds the line separator `U+2028` in a step
    When the project's suite runs on 0.13.0
    Then the system receives a failure code from the process, as it does for a project that uses need tags
    And the reader of the verdict sees the feature file refused

  @D76
  Scenario: A host said to have everything runs every scenario when every need's check agrees
    Given the project tells the runner, in its test file, that this host is expected to have everything its scenarios need
    And the project declares the needs "sandbox" and "administrator", each once, with its explanation and its check, and both checks answer yes on this host
    And the scenario "a sandboxed run is confined" carries a tag naming "sandbox" and the scenario "an elevated run is confined" carries a tag naming "administrator"
    When the suite runs on this host
    Then the run shows both "a sandboxed run is confined" and "an elevated run is confined" running
    And the run reports no scenario as not run on this host

  @D77 @D119
  Scenario: A host said to have everything is red when a need's check says it lacks one, and the run names that need's declaration
    Given the project tells the runner, in its test file, that this host is expected to have everything its scenarios need
    And the project declares the need "sandbox" once, at line 8 of its file "needs.js", with its explanation and its check, which answers no on this host
    And the scenario "a sandboxed run is confined" carries a tag naming "sandbox"
    And the scenario "the counter is saved" carries no need tag and passes
    When the suite runs on this host in either runner
    Then the system receives a failure code from the process
    And the run names "sandbox"
    And the message names "needs.js", line 8, as the declaration whose check answered no

  @D77
  Scenario: On vitest a host said to have everything is judged for the directory as a whole
    Given a feature directory of 3 feature files on vitest, one test file per feature file
    And the project tells the runner that this host is expected to have everything its scenarios need
    And the project declares the need "sandbox" for the directory, once, with its explanation and its check, which answers no on this host
    And only the feature run by the second test file carries a tag naming "sandbox"
    And every scenario with no need tag passes
    When the full run completes
    Then the system receives a failure code from the process
    And the run names "sandbox" for the directory as a whole
