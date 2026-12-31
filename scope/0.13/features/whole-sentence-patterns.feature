Feature: Whole-sentence patterns
  A pattern binds a whole sentence or nothing. A regex pattern is accepted
  only in the whole-sentence form: it starts with ^, ends with $, keeps any
  alternation bar inside a group, and has no multi-line flag. An exact string
  is accepted as it is. The check reads how a pattern is written, never what
  it means, so a correct pattern written another way is refused all the same,
  with a refusal that says so. Both runners keep one spelling and one rule.
  The JavaScript runner writes a pattern between slashes; the Rust runner
  writes it as a plain string.

  @D4
  Scenario: A pattern in the whole-sentence form binds only a sentence it matches from first character to last
    Given a step author in either runner defines a pattern that starts with ^ and ends with $, for "the counter is" followed by a number: `/^the counter is (\d+)$/` in the JavaScript runner, `^the counter is (\d+)$` in the Rust runner
    And a feature holds the sentences "the counter is 5" and "the counter is 5 today"
    When the suite runs
    Then the run shows "the counter is 5" running the code of that definition
    And the run names "the counter is 5 today" as a sentence with no step code

  @D4
  Scenario: A pattern that keeps its alternation bar inside a group is accepted
    Given a step author in either runner defines a pattern for "I add" or "I subtract" followed by a number, with the bar between the two words inside a group: `/^I (add|subtract) (\d+)$/` in the JavaScript runner, `^I (add|subtract) (\d+)$` in the Rust runner
    And a feature holds the sentences "I add 5" and "I subtract 2"
    When the suite runs
    Then the run shows "I add 5" and "I subtract 2" each running the code of that definition

  @D4
  Scenario: An exact string binds only the identical sentence
    Given a step author in either runner defines the exact string "the counter is reset"
    And a feature holds the sentences "the counter is reset" and "the counter is reset twice"
    When the suite runs
    Then the run shows "the counter is reset" running the code of that definition
    And the run names "the counter is reset twice" as a sentence with no step code

  @D5 @D119
  Scenario Outline: A pattern with <fault> is refused when it is defined
    Given a step author defines a pattern for "the counter is" followed by a number, written with <fault>: <javascript> in the JavaScript runner, <rust> in the Rust runner
    When the suite runs in either runner
    Then the step author sees a refusal that names the pattern
    And the refusal names the file and the line where the pattern is defined
    And the refusal says the pattern is not written in the whole-sentence form because it has <fault>
    And the refusal shows the accepted form
    And the refusal says the pattern may still be a correct one, and that it is refused because the check reads how a pattern is written, never what it means
    And no sentence is bound to that pattern

    Examples:
      | fault               | javascript                  | rust                         |
      | no `^` at the start | `/the counter is (\d+)$/`   | `the counter is (\d+)$`      |
      | no `$` at the end   | `/^the counter is (\d+)/`   | `^the counter is (\d+)`      |
      | the multi-line flag | `/^the counter is (\d+)$/m` | `^(?m)the counter is (\d+)$` |

  @D5 @D119
  Scenario: A pattern with a bar outside every group is refused when it is defined
    Given a step author defines a pattern meant for "I add" or "I subtract" followed by a number, with the alternation bar outside every group: `/^I add (\d+)|I subtract (\d+)$/` in the JavaScript runner, `^I add (\d+)|I subtract (\d+)$` in the Rust runner
    When the suite runs in either runner
    Then the step author sees a refusal that names the pattern
    And the refusal names the file and the line where the pattern is defined
    And the refusal says the pattern is not written in the whole-sentence form because it has a bar outside every group
    And the refusal shows the accepted form
    And the refusal says the pattern may still be a correct one, and that it is refused because the check reads how a pattern is written, never what it means
    And no sentence is bound to that pattern

  @D6 @D119
  Scenario: In the Rust runner a case marker written before the ^ is refused
    Given a step author in the Rust runner defines a pattern whose marker for ignoring case comes before the ^, `(?i)^the counter is (\d+)$`
    When the suite runs
    Then the step author sees the refusal given to any pattern that does not start with ^
    And the refusal names the file and the line where the pattern is defined
    And the accepted form the refusal shows has the marker after the ^, `^(?i)the counter is (\d+)$`
    And no sentence is bound to that pattern

  @D7
  Scenario: A pattern and the same pattern plus an ending each run their own step code
    Given a step author defines two whole-sentence patterns, one for "the pairing fails" and one for "the pairing fails with the reason" followed by a reason, written as the JavaScript runner writes them: `/^the pairing fails$/` and `/^the pairing fails with the reason (.+)$/`
    And a feature holds the sentences "the pairing fails" and "the pairing fails with the reason timeout"
    When the suite runs
    Then the run shows "the pairing fails" running the code of the first definition
    And the run shows "the pairing fails with the reason timeout" running the code of the second definition
    And the run reports no collision between the two definitions

  @D8 @D119
  Scenario Outline: A pattern carrying <flag> is refused when it is defined
    Given a step author in the JavaScript runner defines a pattern for "the counter is" followed by a number that carries <flag>, <pattern>
    When the suite runs
    Then the step author sees a refusal that names the pattern and <flag>
    And the refusal names the file and the line where the pattern is defined
    And the refusal says what <flag> would do to the step
    And the refusal says to remove <flag>
    And no sentence is bound to that pattern

    Examples:
      | flag            | pattern                     |
      | the global flag | `/^the counter is (\d+)$/g` |
      | the sticky flag | `/^the counter is (\d+)$/y` |

  @D54
  Scenario: In the JavaScript runner a whole-sentence pattern that ignores case binds a sentence differing only in capitals
    Given a step author in the JavaScript runner defines a whole-sentence pattern for "the counter is" followed by a number, carrying the flag for ignoring case, `/^the counter is (\d+)$/i`
    And a feature holds the sentence "The Counter is 5"
    When the suite runs
    Then the run shows "The Counter is 5" running the code of that definition

  @D58 @D54
  Scenario: In the Rust runner a case marker written after the ^ binds a sentence differing only in capitals
    Given a step author in the Rust runner defines a pattern for "the counter is" followed by a number, with the marker for ignoring case after the ^, `^(?i)the counter is (\d+)$`
    And a feature holds the sentence "The Counter is 5"
    When the suite runs
    Then the run shows "The Counter is 5" running the code of that definition
