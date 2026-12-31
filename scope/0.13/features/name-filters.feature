Feature: Name filters that run nothing
  A run that a name filter reduces to nothing is red, and its message gives
  the true reason the filter ran nothing.

  @D32
  Scenario: A name filter that reaches only a scenario with no step code gives the true reason
    Given a scenario "the counter glows" that has no step code and is listed in no debt register
    When the suite runs with a name filter that matches only "the counter glows"
    Then the system receives a failure code from the process
    And the reader of the verdict sees that the matched scenario has no step code and is in no register
    And the message does not say that the filter matched only scenarios held in the register

  @D55
  Scenario: A name filter that reaches only scenarios held in the debt register says so
    Given a scenario "the counter glows" held in the debt register
    When the suite runs on Node with a name filter that matches only "the counter glows"
    Then the system receives a failure code from the process
    And the reader of the verdict sees that the filter matched only scenarios held in the register
