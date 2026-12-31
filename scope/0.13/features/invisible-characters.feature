Feature: Invisible characters and control codes in a feature file
  A feature file means what a reader sees in it. Both runners refuse a file
  that holds an invisible character, a character that makes text display in
  another order than it is stored, a character that looks like an ordinary
  space and is not one, or a character that begins a terminal control code,
  wherever it stands, comments included, and run nothing from it. The
  refused characters are a fixed list, the same in both runners. The one exception is a single byte-order mark as the very first
  character, which both runners skip. Characters are named here by their
  Unicode numbers, such as `U+2028`, the line separator.

  @D15
  Scenario: A byte-order mark as the very first character is skipped by both runners
    Given a feature file whose first character is one byte-order mark, followed by a feature "Counter" holding one scenario
    When each runner reads the file
    Then both runners read the feature title "Counter" with no mark before it
    And both runners give the same steps, titles and cells from the file

  @D15
  Scenario: A file with none of the refused characters reads the same in both runners
    Given a feature file "counter.feature" holding a feature with one scenario and none of the refused characters
    When each runner reads the file
    Then both runners give the same steps, titles and cells from it

  @D16
  Scenario Outline: A feature file holding <character> is refused
    Given a feature file "counter.feature" holding <character> in the step "the counter is 5", at line <line>, column <column>
    When each runner reads the file
    Then both runners refuse the file in the same words
    And the refusal names "counter.feature", line <line>, column <column> and the character found there
    And no scenario from "counter.feature" runs

    Examples:
      | character                                     | line | column |
      | `U+2028`                                      | 4    | 9      |
      | `U+2029`                                      | 4    | 12     |
      | a carriage return not followed by a line feed | 4    | 26     |
      | `U+0085`                                      | 5    | 9      |
      | `U+FEFF` away from the start                  | 5    | 15     |

  @D16
  Scenario Outline: An invisible character is refused wherever it stands: <character> <place>
    Given a feature file "counter.feature" holding <character> <place>, at line <line>, column <column>
    When each runner reads the file
    Then both runners refuse the file in the same words
    And the refusal names "counter.feature", line <line>, column <column> and the character found there
    And no scenario from "counter.feature" runs

    Examples:
      | character                                     | place                                       | line | column |
      | `U+2028`                                      | in a scenario title                         | 3    | 13     |
      | `U+2029`                                      | in a tag line                               | 2    | 5      |
      | `U+0085`                                      | in a table cell                             | 6    | 9      |
      | `U+2028`                                      | in a comment line                           | 7    | 5      |
      | a carriage return not followed by a line feed | in a comment line                           | 7    | 12     |
      | `U+0085`                                      | in a comment line                           | 7    | 7      |
      | `U+2029`                                      | as the last character of the file           | 9    | 33     |
      | a carriage return not followed by a line feed | as the last character of the file           | 9    | 33     |
      | `U+0085`                                      | as the last character of the file           | 9    | 33     |
      | `U+FEFF`                                      | as a second byte-order mark after the first | 1    | 2      |

  @D65
  Scenario Outline: A feature file holding the control character <character> <place> is refused
    Given a feature file "counter.feature" holding <name>, <character>, <place>, at line <line>, column <column>
    When each runner reads the file
    Then both runners refuse the file in the same words as the refusal for `U+2028` at that same place, apart from the character it names
    And the refusal names "counter.feature", line <line>, column <column> and the character found there
    And no scenario from "counter.feature" runs

    Examples:
      | name                                                          | character | place               | line | column |
      | the escape character, with which a terminal control code begins | `U+001B`  | in a scenario title | 3    | 13     |
      | the single character some terminals take for the same opening   | `U+009B`  | in a scenario title | 3    | 13     |
      | the escape character, with which a terminal control code begins | `U+001B`  | in a step           | 4    | 9      |
      | the single character some terminals take for the same opening   | `U+009B`  | in a comment line   | 7    | 5      |

  @D137
  Scenario Outline: A feature file holding <kind>, <character>, <place> is refused
    Given a feature file "counter.feature" holding <kind>, <character>, <place>, at line <line>, column <column>
    When each runner reads the file
    Then both runners refuse the file in the same words as the refusal for `U+2028` at that same place, apart from the character it names
    And the refusal names "counter.feature", line <line>, column <column> and the character found there
    And no scenario from "counter.feature" runs

    Examples:
      | kind                                                        | character | place               | line | column |
      | a character that reverses the order in which text is shown  | `U+202E`  | in a step           | 4    | 9      |
      | a mark that sets the direction of the text beside it        | `U+200F`  | in a scenario title | 3    | 13     |
      | a character that isolates a run of text for its direction   | `U+2066`  | in a comment line   | 7    | 5      |
      | a zero-width space                                          | `U+200B`  | in a scenario title | 3    | 13     |
      | a zero-width joiner                                         | `U+200D`  | in a table cell     | 6    | 9      |
      | a soft hyphen                                               | `U+00AD`  | in a step           | 4    | 9      |
      | a word joiner                                               | `U+2060`  | in a tag line       | 2    | 5      |
      | a non-breaking space                                        | `U+00A0`  | in a step           | 4    | 9      |
      | a narrow non-breaking space                                 | `U+202F`  | in a table cell     | 6    | 9      |
      | an ideographic space                                        | `U+3000`  | in a scenario title | 3    | 13     |

  @D137
  Scenario: A character that looks like a Latin letter and belongs to another alphabet is not refused
    Given a feature file "counter.feature" whose scenario title holds the Cyrillic letter `U+0430` where a reader sees the Latin letter "a"
    When each runner reads the file
    Then both runners read the file and give the same steps, titles and cells from it
