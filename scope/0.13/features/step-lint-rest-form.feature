Feature: The step lint sights every spelling of the rest form
  The step lint sights a callback or a wrapper type that takes whatever
  arrives in the rest form, however it is spelled, as it sights the plain
  spelling. A marker with a reason sanctions the use. The lint stays
  advisory: it blocks no run.

  @D33
  Scenario Outline: The step lint sights the rest form <spelling>
    Given step code in which a step takes whatever arrives in the rest form, <spelling>, on the line <line>
    When the step lint reads the step code with its default settings
    Then the step author sees a finding for that line naming the rule, the line and the marker that would sanction it
    And the suite still runs, since the finding blocks no run

    Examples:
      | spelling                            | line                                                                |
      | written with type annotations       | `reg.define(/^I add (\d+)$/, (w: World, ...args: string[]) => {})` |
      | written without the world parameter | `reg.define(/^I add (\d+)$/, (...args) => {})`                     |
      | written destructured                | `reg.define(/^I add (\d+)$/, (w, ...[amount]) => {})`              |
      | in a wrapper type                   | `type TableStep = (w: World, ...args: string[]) => void`           |

  @D33
  Scenario: A marker with a reason sanctions a rest form the lint sights
    Given step code in which a step takes whatever arrives in the rest form, without the world parameter, on the line `reg.define(/^I add (\d+)$/, (...args) => {})`
    And the line carries a marker that names its rule and gives a reason
    When the step lint reads the step code with its default settings
    Then the step author sees no finding for that line
