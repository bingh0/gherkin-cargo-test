Feature: Skips, late failures and red runs, as ruled on 2026-12-03
  A test file's own skip is judged on a full run, on every runtime alike,
  whether or not the run asked for a manifest, and a test file that skips
  everything is red where the runner can tell it from a name filter. A
  runner call whose own account is red when it comes to place its manifest
  places it only if a row of it reads failed, so an all-unmet run places
  none. On vitest the manifest waits for the end of the whole run, and on Bun
  every full run with a manifest goes through the check, whatever runner is
  bound.

  @D160
  Scenario: A run of one test file is not judged for a scenario the test file itself skips
    Given a test file that turns the scenario "a sandboxed run is confined" into a skipped test itself
    And no tag on "a sandboxed run is confined" names a need
    When only that test file is run, by its path
    Then the system receives a success code from the process
    And the reader of the verdict sees no line about a skip in the test file

  @D161
  Scenario Outline: A test file that skips every scenario and the runner's own checks is red on <runtime>
    Given a test file for <runtime> that skips the whole runner call, its scenarios and its checks, which asked for a manifest
    And a manifest from an earlier full run is on disk
    When the full run completes on <runtime>
    Then the system receives a failure code from the process
    And the run names the scenarios the test file skipped
    And a reader of the manifest finds the earlier manifest byte-for-byte as it was

    Examples:
      | runtime |
      | Node    |
      | Bun     |
      | vitest  |

  @D162
  Scenario: A scenario the test file itself skips turns the run red when no manifest was asked for
    Given a test file that turns the scenario "a sandboxed run is confined" into a skipped test itself and asks for no manifest
    And no tag on "a sandboxed run is confined" names a need
    When the full run completes
    Then the system receives a failure code from the process
    And the run names "a sandboxed run is confined"

  @D163
  Scenario: On vitest a failure that lands after the last test file ended withholds the manifest
    Given a suite on vitest with the reporter whose last scenario leaves a file read behind it that fails
    And the failure lands after vitest has ended that scenario's test file
    When the full run completes
    Then the system receives a failure code from the process
    And no manifest from this run is in place

  @D164
  Scenario: On Bun a bound runner's full run places its manifest only through the check
    Given a test file on Bun that binds the runner to a test function of its own and asks for a manifest
    When the full run completes on Bun without the check
    Then the system receives a failure code from the process
    And no manifest from this run is in place

  @D165
  Scenario: A run in which every scenario is unmet places no manifest
    Given the project declares the need "sandbox" once, with its explanation and its check, which answers no on this host
    And every scenario of the suite carries a tag naming the need "sandbox"
    And a manifest from an earlier full run is on disk
    When the suite runs on this host
    Then the system receives a failure code from the process
    And a reader of the manifest finds the earlier manifest byte-for-byte as it was
