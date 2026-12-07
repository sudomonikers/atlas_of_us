// =============================================================================
// Atlas of Us — Characteristics sub-graph seed
// Spec: documentation/data_model/characteristics/characteristics.md
//
// One static Characteristic node per characteristic: a fact about a person
// that's one of a few choices, rather than a number, such as which hand they
// use or their eye color. A Person links to the ones they've answered with
// HAS_CHARACTERISTIC {value, setAt}, `value` being one of the `choices`.
// `order` is the order they're asked in, `question` what Atlas asks, and
// `description` what the characteristic is and what the Atlas does with it.
// Sex also decides who a person's readings in Abilities are compared with:
// people of that sex and their age, or everyone their age when they haven't
// said.
//
// Idempotent: safe to re-run. MERGE on name, everything else overwritten from
// this file on every run. id is set once, when the characteristic is first
// created, so it never changes on a re-run.
// =============================================================================


// -----------------------------------------------------------------------------
// 0. Constraints
// -----------------------------------------------------------------------------

CREATE CONSTRAINT characteristic_name_unique IF NOT EXISTS
FOR (n:Characteristic) REQUIRE n.name IS UNIQUE;

CREATE CONSTRAINT characteristic_id_unique IF NOT EXISTS
FOR (n:Characteristic) REQUIRE n.id IS UNIQUE;


// -----------------------------------------------------------------------------
// 1. Characteristics
// -----------------------------------------------------------------------------

UNWIND [
  { name: "Sex", order: 0,
    question: "Men's and women's bodies differ quite a bit, so I compare your readings with people of your sex and age. What's your sex? Skip it to be compared with everyone your age.",
    description: "Bodies differ by sex in size, strength and fitness, so most of the comparisons in Abilities are kept for men and women separately. Your readings are compared with people of your sex and age, or with everyone your age when you haven't said.",
    choices: ["Female", "Male"] },
  { name: "Handedness", order: 1,
    question: "Which hand do you use most, for writing, throwing or using a fork?",
    description: "The hand you use most is usually your stronger and quicker one. About one person in ten is left-handed, and a few use both hands equally. Abilities names your hand in the steps of the tests done with one.",
    choices: ["Right", "Left", "Both"] },
  { name: "Eye Color", order: 2,
    question: "What color are your eyes?",
    description: "Eye color comes from how much melanin is in the iris: brown eyes have a lot, and blue and gray eyes very little, so their color comes from light scattering, as the sky's does. Brown is the most common eye color in the world.",
    choices: ["Brown", "Hazel", "Amber", "Green", "Blue", "Gray"] },
  { name: "Hair Color", order: 3,
    question: "What color is your hair naturally, or was it before it went gray?",
    description: "Natural hair color comes from two pigments: eumelanin, which makes hair black or brown, and pheomelanin, which makes it red. Blonde hair has little of either, and hair turns gray as its pigment stops being made.",
    choices: ["Black", "Dark brown", "Light brown", "Blonde", "Red", "Auburn"] },
  { name: "Blood Type", order: 4,
    question: "What's your blood type? It's on a blood donor card, and your doctor may have it on record.",
    description: "Blood type is set by markers on red blood cells: A, B, both (AB) or neither (O), and whether the Rh factor is there (+) or not (-). It decides whose blood you can safely be given, and O- can be given to almost anyone.",
    choices: ["O+", "O-", "A+", "A-", "B+", "B-", "AB+", "AB-"] }
] AS c
MERGE (n:Characteristic {name: c.name})
ON CREATE SET n:Atlas, n.id = randomUUID()
SET n.order = c.order,
    n.question = c.question,
    n.description = c.description,
    n.choices = c.choices;
