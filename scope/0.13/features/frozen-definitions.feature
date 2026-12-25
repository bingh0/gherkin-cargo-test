Feature: Frozen step definitions
  In the JavaScript runner the set of step definitions the runner checked is
  the set that runs. Every step is defined before the runner first looks up a
  sentence; from that first lookup the set is frozen, during a run, after a
  bare lookup, and between two runs of a hand-built tool alike.

  @D13
  Scenario: Every sentence runs step code that was part of the check
    Given a step author in the JavaScript runner defines, before the first scenario runs, a pattern for "I add" followed by a number, `/^I add (\d+)$/`, and a pattern for "the counter is" followed by a number, `/^the counter is (\d+)$/`
    And a feature holds the sentences "I add 3" and "the counter is 3"
    When the suite runs
    Then the run shows "I add 3" running the code of `/^I add (\d+)$/` and "the counter is 3" running the code of `/^the counter is (\d+)$/`
    And the system receives a success code from the process

  @D14 @D119
  Scenario: A step defined by a step's own code during a run is refused, naming the late definition's place
    Given a step author in the JavaScript runner defines, before the first scenario runs, a pattern for "I add" followed by a number, `/^I add (\d+)$/`, and a pattern for "the counter is" followed by a number, `/^the counter is (\d+)$/`
    And a feature holds the sentence "I add 3" followed by the sentence "the counter is 3"
    And the code of the step "I add 3" defines a second, rival pattern for "the counter is" followed by a number, `/^the counter is (\d+)$/`, at line 12 of "counter.steps.js", when it runs
    When the suite runs
    Then the step author sees a refusal saying the set of definitions is frozen once matching has started
    And the refusal says every step is defined before the first scenario runs
    And the refusal names "counter.steps.js", line 12
    And the system receives a failure code from the process
    And the run shows "the counter is 3" running the code of the first definition

  @D14 @D119
  Scenario: A step defined after a bare lookup, with no run, is refused, naming the late definition's place
    Given a hand-built tool on the JavaScript runner that has defined a pattern for "I add" followed by a number, `/^I add (\d+)$/`
    And the tool has looked up the sentence "I add 3" without running any step
    When the tool defines a new pattern for "the total is" followed by a number, `/^the total is (\d+)$/`, at line 30 of "tool.js"
    Then the tool's author sees a refusal saying the set of definitions is frozen once matching has started
    And the refusal names "tool.js", line 30

  @D14 @D119
  Scenario: A step defined by a hand-built tool between two of its runs is refused, naming the late definition's place
    Given a hand-built tool on the JavaScript runner that has run its steps once
    When the tool defines a new pattern for "the total is" followed by a number, `/^the total is (\d+)$/`, at line 44 of "tool.js", before its second run
    Then the tool's author sees a refusal saying the set of definitions is frozen once matching has started
    And the refusal names "tool.js", line 44
    And the second run binds the same definitions the first run checked

  @D14 @D119
  Scenario: A late definition whose place the runner cannot find is refused with a message that says so and names no place
    Given a hand-built tool on the JavaScript runner that has looked up the sentence "I add 3"
    And the runner cannot read the file and line of the tool's code that makes its next definition
    When the tool defines a new pattern for "the total is" followed by a number, `/^the total is (\d+)$/`
    Then the tool's author sees a refusal saying the set of definitions is frozen once matching has started
    And the refusal says the place of the definition could not be found
    And the refusal names no file and no line
