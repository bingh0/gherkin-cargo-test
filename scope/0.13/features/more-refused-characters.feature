Feature: More refused characters, and files that are not valid UTF-8
  Ruled during the build, after the first refused characters were built: the
  fixed list also holds tag characters, characters shown as an empty space,
  the other control characters and format characters that are not shown;
  variation selectors, which emoji need, stay accepted. A feature file whose
  bytes are not valid UTF-8 is refused by both runners, so that no bad byte
  is read as a replacement character.

  @D150
  Scenario Outline: A feature file holding <kind>, <character>, <place> is refused like any other refused character
    Given a feature file "counter.feature" holding <kind>, <character>, <place>, at line <line>, column <column>
    When each runner reads the file
    Then both runners refuse the file in the same words as the refusal for `U+2028` at that same place, apart from the character it names
    And the refusal names "counter.feature", line <line>, column <column> and the character found there
    And no scenario from "counter.feature" runs

    Examples:
      | kind                                                  | character | place               | line | column |
      | a tag character, which is not shown                   | `U+E0041` | in a step           | 4    | 9      |
      | a filler that is shown as an empty space              | `U+3164`  | in a scenario title | 3    | 13     |
      | a blank that is shown as an empty space               | `U+2800`  | in a table cell     | 6    | 9      |
      | a control character that erases what a terminal shows | `U+0008`  | in a step           | 4    | 9      |
      | a control character that opens a terminal command     | `U+009D`  | in a comment line   | 7    | 5      |
      | a variation selector of a script that is not shown    | `U+180B`  | in a scenario title | 3    | 13     |
      | a deprecated format character                         | `U+206A`  | in a tag line       | 2    | 5      |
      | an annotation character                               | `U+FFF9`  | in a step           | 4    | 9      |

  @D150
  Scenario: A variation selector that an emoji needs is not refused
    Given a feature file "counter.feature" whose scenario title holds an emoji followed by the variation selector `U+FE0F`
    When each runner reads the file
    Then both runners read the file and give the same steps, titles and cells from it

  @D149
  Scenario: A feature file whose bytes are not valid UTF-8 is refused by both runners
    Given a feature file "counter.feature" saved in an older one-byte encoding, with a no-break space as the single byte `0xA0` in the step on line 4
    When each runner reads the file
    Then both runners refuse the file, naming "counter.feature" and line 4 and saying to save the file as UTF-8
    And neither runner reads the file with a replacement character in place of the bad byte
    And no scenario from "counter.feature" runs
