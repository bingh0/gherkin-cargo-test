Feature: Step code the runner can read
  In the JavaScript runner a guard checks that a handler takes what its
  sentence produces. The guard reads the handler's real source. A handler
  whose parameters cannot be read is refused when it is defined, because the
  guard could not check it. A refusal from the guard offers only fixes that
  resolve the mismatch.

  @D10
  Scenario Outline: A plain handler whose <where> mentions native code is still checked by the guard
    Given a step author in the JavaScript runner defines a pattern for "I add" followed by a number, `/^I add (\d+)$/`
    And its handler is a plain function that takes only the world and not the number, `(w) => {}`, with a <where> holding the text "[native code]"
    And a feature holds the sentence "I add 5"
    When the suite runs
    Then the definition is accepted when it is made
    And the step author sees the guard's refusal naming `/^I add (\d+)$/` as a handler that does not take the value its sentence produces

    Examples:
      | where   |
      | comment |
      | string  |

  @D11 @D119
  Scenario Outline: A handler that is a <handler> is refused when it is defined
    Given a step author in the JavaScript runner defines a pattern for "I add" followed by a number, `/^I add (\d+)$/`, with a <handler> as its handler
    When the suite runs
    Then the step author sees a refusal that names the pattern `/^I add (\d+)$/`
    And the refusal names the file and the line where the step is defined
    And the refusal says the handler's parameters cannot be read, so the guard cannot check what it takes
    And the refusal says to pass a plain function
    And no sentence is bound to that pattern

    Examples:
      | handler         |
      | bound function  |
      | Proxy           |
      | native function |

  @D12
  Scenario: A handler that describes itself with parameters it does not have is refused by its real source
    Given a step author in the JavaScript runner defines a pattern for "I add" followed by a number, `/^I add (\d+)$/`
    And its handler takes only the world, but carries a description of its own that shows the world and an amount, "(world, amount)"
    And a feature holds the sentence "I add 5"
    When the suite runs
    Then the step author sees the guard's refusal naming `/^I add (\d+)$/` as a handler that does not take the value its sentence produces

  @D12
  Scenario: A handler that describes itself with fewer parameters than it has is accepted by its real source
    Given a step author in the JavaScript runner defines a pattern for "I add" followed by a number, `/^I add (\d+)$/`
    And its handler takes the world and the amount, but carries a description of its own that shows the world only, "(world)"
    And a feature holds the sentence "I add 5"
    When the suite runs
    Then the run shows "I add 5" running the code of that handler
    And the system receives a success code from the process

  @D34
  Scenario Outline: The refusal for a handler that <mismatch> offers only fixes that resolve it
    Given a step author in the JavaScript runner defines a pattern for "I add" followed by a number, `/^I add (\d+)$/`, with a handler that <mismatch>, <handler>
    And a feature holds the sentence "I add 5"
    When the suite runs
    Then the step author sees a refusal naming two fixes: take the value plainly, or make that part of the pattern produce no value
    And the refusal does not offer, as a fix, the rest form that takes whatever arrives, `(w, ...args)`

    Examples:
      | mismatch                         | handler                 |
      | takes only the world             | `(w) => {}`             |
      | gives its amount a default value | `(w, amount = 1) => {}` |
