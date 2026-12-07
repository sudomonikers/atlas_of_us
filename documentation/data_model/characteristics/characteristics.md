# Characteristics Graph
Some facts about a person aren't a number to measure, a skill to learn or a trait to score: they're one of a few
choices, and they rarely change. Which hand someone uses, the color of their eyes and their blood type are each simply
one answer from a short list. The Characteristics graph holds these facts. The model is a handful of static
Characteristic nodes, and a person's characteristics are their answers to them.

There are five, asked in this order:

| Characteristic | Choices |
|---|---|
| Sex | Female, Male |
| Handedness | Right, Left, Both |
| Eye Color | Brown, Hazel, Amber, Green, Blue, Gray |
| Hair Color | Black, Dark brown, Light brown, Blonde, Red, Auburn |
| Blood Type | O+, O-, A+, A-, B+, B-, AB+, AB- |

A person answers each once, can change an answer, and can take it back. No answer means they haven't said. Their
profile shows the ones they've answered, which others see only when they make it public.

Two characteristics reach into the Abilities graph. A person's sex decides who their measurements are compared with:
the norms for people of that sex and their age, or for everyone their age when they haven't said, so changing it works
out their abilities again. Which hand they use names the hand in the steps of the tests done with one.

## Nodes

| Label | Key properties | What it is |
|---|---|---|
| Characteristic | `id`, `name` (unique), `order`, `question`, `description`, `choices` | A fact about a person that's one of a few choices. `question` is what Atlas asks, `description` what the characteristic is and what the Atlas does with the answer, `choices` what can be answered, and `order` the order they're asked in |

## Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| HAS_CHARACTERISTIC | Person → Characteristic | `value`, `setAt` | Their answer, one of its `choices`. No relationship means they haven't said |

## Example
```cypher
(sex:Characteristic {name: "Sex", order: 0, choices: ["Female", "Male"]})
(hand:Characteristic {name: "Handedness", order: 1, choices: ["Right", "Left", "Both"]})

// Lulu is a left-handed woman, so her grip strength is compared with women her age, and the one-handed tests name her left hand
(lulu)-[:HAS_CHARACTERISTIC {value: "Female", setAt: datetime("2026-11-02T18:04:00Z")}]->(sex)
(lulu)-[:HAS_CHARACTERISTIC {value: "Left", setAt: datetime("2026-11-02T18:04:10Z")}]->(hand)

// Andrew is a man with type O+ blood, and hasn't said which hand he uses, so the one-handed tests say "your stronger hand"
(andrew)-[:HAS_CHARACTERISTIC {value: "Male"}]->(sex)
(andrew)-[:HAS_CHARACTERISTIC {value: "O+"}]->(:Characteristic {name: "Blood Type"})
```
