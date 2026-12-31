Feature: Feature names in one folder
  A scenario's test name is built from its feature's name and its title. A
  title is unique within a file; a feature name is unique within a folder,
  so a test name points at exactly one scenario.

  @D95
  Scenario: Feature files with names of their own give every scenario its own test name
    Given the folder "features" holds "counter.feature", declaring the feature "Counter", and "ledger.feature", declaring the feature "Ledger"
    And each of the two files holds a scenario titled "a total is shown"
    When the suite runs
    Then the reader of the verdict sees two different test names for the two scenarios, one naming "Counter" and one naming "Ledger"

  @D145
  Scenario: Two scenarios that would share one test name are refused
    Given the folder "features" holds "counter.feature", declaring the feature "Counter", with a scenario titled "totals :: a total is shown"
    And the folder holds "totals.feature", declaring the feature "Counter :: totals", with a scenario titled "a total is shown"
    When the suite runs in either runner
    Then the system receives a failure code from the process
    And the author sees a refusal that names both scenarios, "counter.feature" and "totals.feature", and the line of each
    And no scenario from either file runs

  @D96
  Scenario: Two feature files in one folder declaring the same feature name turn the run red
    Given the folder "features" holds "counter.feature" and "tally.feature", each declaring the feature "Counter"
    When the suite runs in either runner
    Then the system receives a failure code from the process
    And the run names both "counter.feature" and "tally.feature"
