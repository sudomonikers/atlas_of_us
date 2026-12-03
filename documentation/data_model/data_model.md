# Data Specification For The Atlas Of Us
This is the big one. Most of the app is inside the data. The core idea is that this is a graph database with a huge monstrous-level graph database containing many sub graphs. All that a human can be in contained within this data, as well as all that many many different people are. Because all the data is so interwoven, this is a monolithic database. The rest of this document is broken up into explanations of the various sub graphs and their individual business rules. After each sub graph explanation will be a section on how the various subgraphs interact.

## Ids
Every node or relationship referred to from outside the database (in the UI, a URL, a job or an event) has an `id`: a uuid set when it's created, unique for its label. Seeded nodes are matched on their natural key, such as a trait's `name`, and keep their `id` when the seed is re-run.

## Individual Possibilities Graphs
The following sections are the core graphs related to all a human can be individually. In each of the graphs we will follow several People to see how they interact with the graph. Here is each person's node, which we will reference for the rest of this document:
```cypher
CREATE (andrew:Person {id: "0b6f3c1e-2d4a-4c8e-9f1a-7e5d2b8c4a10", name: "Andrew Link", username: "sudomoniker"});
CREATE (lulu:Person {id: "9c2e7a4b-5f1d-4e3a-8b6c-1d0f9e8a7b23", name: "Lulu Li", username: "lzy7717"});
```

A Person with an account signs in as a user in the Atlas's Cognito user pool (`infrastructure/cognito.tf`), which holds
their password. `cognitoSub` (unique) is that user's `sub`, the subject of every access token they're given, and is how
the api finds who's calling.

A Person's settings in the app are on their PersonConfig, made the first time they change one. A setting that isn't there is at its default, false.

| Property | Meaning |
|---|---|
| `abilitiesIntroSeen` | They've been through the story that opens Abilities |
| `personalityIntroSeen` | They've been through the story that opens Personality |
| `sceneStartNoteHidden` | They've turned off the note on getting the most out of a scene |

```cypher
(andrew)-[:HAS_CONFIG]->(:PersonConfig {abilitiesIntroSeen: true})
```

A Person's credits pay for Atlas's written summaries (`documentation/architecture/credits.md`). `credits` is how many
they have left, starting at 3. While they're subscribed, `subscribedUntil` is when the period they've paid for ends,
and `stripeSubscriptionId` is their subscription. `stripeCustomerId` is who they are at Stripe once they've bought
anything. Each Stripe checkout they start is a Checkout, with `settledAt` once what it bought has been added.

| Label | Key properties | What it is |
|---|---|---|
| Checkout | `id` (unique, the Stripe Checkout Session's), `kind` (`pack` or `subscription`), `createdAt`, `settledAt` | A purchase they started |

```cypher
(andrew)-[:CHECKED_OUT]->(:Checkout {id: "cs_test_a1B2c3", kind: "pack", settledAt: datetime()})
```

A person signs up, and resets a forgotten password, with a one-time code texted to their phone. The code is on a
PhoneCode for the number, which stands on its own and is deleted when the account is made or the password reset. Each
number has one, holding the last code sent to it.

| Label | Key properties | What it is |
|---|---|---|
| PhoneCode | `phone` (unique, +E.164), `code`, `expiresAt`, `tries` (wrong codes entered), `sentAt`, `dayStart`, `sendsToday` | The code that shows a person has the phone they're signing up or resetting a password with |

```cypher
(:PhoneCode {phone: "+15555550123", code: "482913", expiresAt: datetime() + duration({minutes: 10}), tries: 0})
```

A person's agents read their Atlas through the MCP server (`documentation/architecture/mcp.md`) with an API key the
person makes. The key itself is shown to them once; its ApiKey holds a SHA-256 hash of it, which is how the api finds
the key a call presents. Revoking a key deletes its ApiKey.

| Label | Key properties | What it is |
|---|---|---|
| ApiKey | `id`, `hash` (unique), `name`, `prefix` (the key's first characters, to tell keys apart), `createdAt`, `lastUsedAt` | A key one of their agents calls with |

```cypher
(andrew)-[:HAS_API_KEY]->(:ApiKey {id: "5d1e...", name: "Claude Code on my laptop", prefix: "atlas_sk_7Hq2", createdAt: datetime()})
```

### Personality Graph
We model a person's personality with the Big Five: Openness, Conscientiousness, Extraversion, Agreeableness and
Neuroticism, each split into six facets as defined by the IPIP-NEO. There is one static node per facet, and a person's
personality is their relationships to those nodes. Each facet node gets an incoming relationship from everyone measured
on it, but queries only use it as an endpoint, so the interesting data is on the relationships. How answers become
scores is in `documentation/architecture/personality.md`.

#### Nodes

| Label | Key properties | What it is |
|---|---|---|
| PersonalityDomain | `key`, `name`, `overview`, `highGood`, `lowGood`, `highWatch`, `lowWatch` | One of the five domains |
| PersonalityTrait | `id`, `name`, `description`, `overview`, `highGood`, `lowGood`, `highWatch`, `lowWatch` | One of the 30 facets, the traits we measure |
| PersonalityScenario | `id`, `name`, `title`, `order` | A scene. `order` is its place in play order, which also sets its scoring batch |
| PersonalityScenarioQuestion | `id`, `key`, `order`, `prompt`, `real_life` | A question in a scene. `key` matches the prompt in the scene's script, the highest `order` is the last question, and `real_life` marks the question about the player's own life |
| JobRunning | `id`, `kind`, `startedAt` | A scoring job in progress for a person, which locks their scenes until it's done |

A Person also carries their personality report, once they've asked for one: `personalityReport`, a JSON string with a
headline, an overview, a paragraph per domain, strengths and things to watch, and `personalityReportAt`.
`personalityScoredAt` is when their trait scores were last worked out, which makes the report stale when it's later.
`personalityReportAskedAt` and `personalityReportFailedAt` are when they last asked for one and when one last couldn't
be written, and `personalityReportCharged` is whether a credit was spent on the last one asked for and is still spent.

#### Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| HAS_FACET | PersonalityDomain → PersonalityTrait | | A domain's six facets |
| INTERACTS_WITH | PersonalityTrait → PersonalityTrait | `description` | How two traits combine, from the first one's point of view |
| HAS_PERSONALITY_TRAIT | Person → PersonalityTrait | `value`, `confidence` | How much of the trait they have, from 0 to 1 with 0.5 typical, and how much their answers say about it. No relationship means unmeasured, not average |
| HAS_QUESTION | PersonalityScenario → PersonalityScenarioQuestion | | A scene's questions |
| ANSWERED | Person → PersonalityScenarioQuestion | `id`, `answer`, `reasoning`, `context`, `facets`, `answeredDate`, `scoring`, `contests` | Their answer, with what they saw before it. `scoring` is the evidence the scorer found in it, and `contests` the person's challenges to that evidence, both JSON lists |
| HAS_JOB | Person → JobRunning | | A job running for them |
| REQUIRES_TRAIT | DreyfusLevel → PersonalityTrait | `level`, `strength`, `reason` | A skill level that takes the trait (see the Skills graph) |
| CORRESPONDS_TO | BodyFunction → PersonalityDomain or PersonalityTrait | `opposite` | An ICF temperament and personality function that matches the domain or trait, or its low end when `opposite` (see the Abilities graph) |
| TAKES_TRAIT | Occupation → PersonalityTrait | `importance`, `opposite` | An occupation the trait matters to, or its low end when `opposite` (see the Occupations graph) |

#### Example
```cypher
(:PersonalityDomain {key: "agreeableness"})-[:HAS_FACET]->(c:PersonalityTrait {name: "Cooperation"})

// Andrew is very cooperative, Lulu much less so
(andrew)-[:HAS_PERSONALITY_TRAIT {value: 0.9, confidence: 0.85}]->(c)
(lulu)-[:HAS_PERSONALITY_TRAIT {value: 0.2, confidence: 0.6}]->(c)

(:PersonalityScenario {name: "the_feud", order: 15})-[:HAS_QUESTION]->(q:PersonalityScenarioQuestion {key: "the_war", order: 2})
(andrew)-[:ANSWERED {answer: "Knock on his door and suggest a mediator", reasoning: "A fence isn't worth years of not speaking", facets: ["Cooperation", "Anger"],
  scoring: '[{"trait":"Cooperation","evidence":"Looks for neutral ground over a fight they could win","level":0.7,"weight":0.6}]'}]->(q)
```

### Topics Graph
The Topics graph is everything a Person can know, understand, believe or value. It's called Topics rather than
Knowledge because some of it isn't provable, or is false. Many people believe false things, and our job is to
understand people, not to verify what they believe.

It's split into Topics and Ideas. An Idea is a **single** piece of information, and a Topic includes many of them. Most
of the graph's value is in how Ideas link: what you need to understand before you can understand an Idea, and how one
Idea can be part of many Topics. "Treat others as you wish to be treated" is shared by Christianity, Islam and Kant's
categorical imperative. Entropy in thermodynamics and entropy in information theory have the same structure but are
different Ideas, linked as analogous. Ideas, like Topics, exist once.

How topics get into the graph and get filled out is in `documentation/architecture/topics.md`.

#### Idea types

| Type | What it is | The tell | Stance a person takes | Examples |
|---|---|---|---|---|
| concept | Something you grasp, well or poorly. Not true or false | "Is this a thing you understand, rather than a statement you could affirm or deny?" | Understanding | Entropy, recursion, supply and demand, a sonnet's form |
| claim | Something true or false, whether or not it's provable | "Could you put 'It is true that…' in front of it?" | Understanding and belief | "The earth is flat," "energy is conserved" |
| norm | An ought. You endorse it or you don't | "Does it tell you what to do, not what is?" | Understanding and endorsement | "Keep your promises," "don't waste food" |
| value | A good you hold, with more or less intensity | "Is it a thing held dear?" | Holding it | Loyalty, autonomy, tradition |

#### Bloom levels
Every topic has six levels, the depths someone can know it to:

| rank | Level | Someone at it |
| --- | --- | --- |
| 1 | Remember | Recalls the topic's facts, terms and basic Ideas |
| 2 | Understand | Explains the Ideas in their own words and says how they connect |
| 3 | Apply | Uses the Ideas in a new situation |
| 4 | Analyze | Breaks the topic into its parts and sees how they relate |
| 5 | Evaluate | Judges claims and arguments in the topic, and defends a position |
| 6 | Create | Puts the Ideas together into something new |

#### Nodes

| Label | Key properties | What it is |
|---|---|---|
| Topic | `id`, `name` (unique), `description`, `aliases`, `vector`, `status`, `prominence` | A subject. `status` is `stub`, `filling`, `ready` or `failed`, as for a skill. `prominence` is how central the subject is to what people know, from 1 to 5: 1 is among the 10 most prominent subjects, 2 the 100, 3 the 1,000, 4 the 10,000 and 5 the 50,000. It's on the topics a taxonomy ranks |
| BloomLevel | `name`, `rank` (1 to 6), `description`, `task`, `mistake`, `who`, `observableSigns`, `exampleEvidence`, `version`, `trust` | One of a topic's six levels, with a second label for which (`Remember` to `Create`). `task` is an exercise someone at the level can do and someone below can't, `mistake` the mistake someone at the level below still makes, and `who` who is usually at it |
| Idea | `id`, `name`, `type`, `description`, `vector` | A single piece of information. Names repeat across fields, so only the `id` is unique |
| Evidence | `id`, `kind` (`note` or `file`), `text` or `fileName`, `contentType`, `size`, `key`, `createdAt` | Something a person offers to show their level in a topic or a skill. A file's bytes live in the evidence bucket under `key` |
| Collection | `id` (unique), `name` (unique), `description` | A group of topics to go through in order, such as General Schooling Knowledge. It isn't a topic: it has no levels, and nobody is placed on it |
| QuizQuestion | `id` (unique), `prompt`, `choices`, `answer`, `explanation`, `createdAt` | A multiple-choice question that shows one level of a topic. `answer` is the index of the right one of its four `choices`, and `explanation` says why it's right |

#### Relationships within Topics

| Relationship | From → To | Directed? | Loops allowed? | Meaning |
| --- | --- | --- | --- | --- |
| HAS_LEVEL | Topic → BloomLevel | yes | n/a | A topic's six levels |
| SUBTOPIC_OF | Topic → Topic | yes | no | A part of a broader field (Organic Chemistry → Chemistry) |
| INCLUDES | Topic → Idea | yes | n/a | An Idea in the topic. An Idea can be in many topics |
| REQUIRES_KNOWLEDGE | Idea → Idea | yes | no | A prerequisite: understand this one first. The only link learning paths follow |
| PRECEDES | Idea → Idea | yes | no | Order in time, for events and history. Kept apart from prerequisites |
| SPECIALIZES | Idea → Idea | yes | no | A narrower form of a broader Idea (Rawls's justice → Justice) |
| CONTRADICTS | Idea — Idea | no | n/a | Ideas that can't both hold. How the graph holds falsehoods without taking sides |
| ANALOGOUS_TO | Idea — Idea | no | yes | The same structure in a different field. Not the same Idea |
| SUPPORTS | Idea → Idea | yes | yes | Evidence or reasoning that leans toward another Idea |
| TESTS | QuizQuestion → BloomLevel | yes | n/a | The level of its topic the question shows |
| CONTAINS | Collection → Topic | yes | n/a | A topic in the collection. `order` is where it comes. A topic can be in many collections |

Skills point into Topics with REQUIRES_KNOWLEDGE from a DreyfusLevel to a BloomLevel (see the Skills graph), and
occupations with TAKES_KNOWLEDGE from an Occupation to a BloomLevel (see the Occupations graph).

#### People and topics

| Relationship | To | Key properties | Meaning |
| --- | --- | --- | --- |
| ENGAGES_TOPIC | BloomLevel | `since`, `updatedAt` | How deeply they know the topic, by their own account. One per topic |
| GAVE_EVIDENCE, ABOUT | Evidence → Topic | | Their evidence for their level. It's about the topic, not the level, so it stays when they move up |
| ANSWERED_QUIZ | QuizQuestion | `choice`, `correct`, `answeredAt` | How they answered a question. `choice` is the index of the choice they picked, or missing when they said they didn't know |
| UNDERSTANDS | Idea | | They grasp it. Any type |
| BELIEVES | Idea (claim) | `conviction` (−1 to +1), `warrant`, `centrality`, `reason`, `since` | Whether they think it's true. Separate from understanding it. 0 conviction is undecided, which is different from no relationship |
| ENDORSES | Idea (norm) | `intensity`, `reason` | Commitment to an ought |
| HOLDS | Idea (value) | `intensity`, `since` | Holding a value dear |
| CURIOUS_ABOUT | Idea or Topic | `intensity` | Interest, which doubles as a learning goal |
| INTIMIDATED_BY, BORED_BY | Idea or Topic | `intensity` | How they feel about it, as for skills |

#### Testing what someone knows
Any topic can be tested. Each of its levels can have a question that TESTS it, and a right answer at a level stands for
every level below it. A person answers a topic's questions from the highest level down, and the first they get right
places them on the topic at that level with ENGAGES_TOPIC, unless they're at a higher level already. A topic that's
filled gets a question on each of its Remember, Understand and Apply levels when its fill is asked for.

A collection groups topics to go through in order, such as General Schooling Knowledge and Life Knowledge, each topic tested at
Remember, Understand and Apply (see `documentation/architecture/collections.md`). A collection's `id` and `name` are
unique (migration `025_collections.cypher`).

#### Example
```cypher
(cot:Topic {name: "Chess Opening Theory"})-[:HAS_LEVEL]->(cotEvaluate:BloomLevel:Evaluate {rank: 5})
(semi:Topic {name: "Semi-Open Games"})-[:SUBTOPIC_OF]->(cot)

(rules:Idea {name: "Rules of chess", type: "concept"})
(center:Idea {name: "Center control", type: "concept"})-[:REQUIRES_KNOWLEDGE]->(rules)
(sic:Idea {name: "Sicilian Defense", type: "concept"})-[:REQUIRES_KNOWLEDGE]->(center)
(naj:Idea {name: "Najdorf Variation", type: "concept"})-[:SPECIALIZES]->(sic)
(castle:Idea {name: "Castle early", type: "norm"})
(kguns:Idea {name: "The King's Gambit is unsound", type: "claim"})-[:CONTRADICTS]-(kgsound:Idea {name: "The King's Gambit is fully playable", type: "claim"})
(semi)-[:INCLUDES]->(sic), (semi)-[:INCLUDES]->(naj), (cot)-[:INCLUDES]->(castle), (cot)-[:INCLUDES]->(kguns)

// Andrew knows the theory well enough to judge it, and thinks the King's Gambit is unsound
(andrew)-[:ENGAGES_TOPIC]->(cotEvaluate)
(andrew)-[:UNDERSTANDS]->(naj)
(andrew)-[:BELIEVES {conviction: 0.8, warrant: "engine and practice"}]->(kguns)
(andrew)-[:GAVE_EVIDENCE]->(:Evidence {kind: "note", text: "Prepared a Najdorf repertoire for my club's league"})-[:ABOUT]->(cot)

// The Pythagorean Theorem is 20th in the General Schooling Knowledge collection, with a question at its Apply level
(:Collection {name: "General Schooling Knowledge"})-[:CONTAINS {order: 20}]->(pythagoras:Topic {name: "Pythagorean Theorem"})
(pythagoras)-[:HAS_LEVEL]->(pythagorasApply:BloomLevel:Apply {rank: 3})
(question:QuizQuestion {
  prompt: "A ladder's base is 5 m from a wall and it reaches 12 m up the wall. How long is the ladder?",
  choices: ["17 m", "13 m", "11 m", "about 10.9 m"], answer: 1,
  explanation: "5² + 12² = 169, and the square root of 169 is 13."
})-[:TESTS]->(pythagorasApply)

// Andrew gets it right, which places Andrew at Apply
(andrew)-[:ANSWERED_QUIZ {choice: 1, correct: true}]->(question)
(andrew)-[:ENGAGES_TOPIC]->(pythagorasApply)

// Lulu disagrees, holds the principles firmly, and wants to learn the Najdorf
(lulu)-[:BELIEVES {conviction: 0.6}]->(kgsound)
(lulu)-[:ENDORSES {intensity: 0.9, reason: "They keep me out of trouble"}]->(castle)
(lulu)-[:CURIOUS_ABOUT {intensity: 0.8}]->(naj)
```

### Skills Graph
Skills are the capabilities a Person has. Andrew may cook at a novice level while Lulu is an expert. Each Skill is its
own node, and each has five levels from the Dreyfus model:

1. **Novice** - Follows rigid rules, no discretionary judgment
2. **Advanced Beginner** - Begins recognizing patterns from experience
3. **Competent** - Can troubleshoot and make deliberate choices
4. **Proficient** - Sees situations holistically, uses maxims and intuition
5. **Expert** - Operates from deep tacit understanding, performance is fluid and intuitive

How skills get into the graph, get filled out and get reviewed is in `documentation/architecture/skills.md`.

#### Nodes

| Label | Key properties | What it is |
|---|---|---|
| Skill | `id`, `name` (unique), `description`, `aliases`, `vector`, `status`, `createdDate`, `abilityScale` | A skill. `status` is `stub`, `filling`, `ready` or `failed`, and `vector` is an embedding of its name, description and aliases. `abilityScale` is `anchored` once its ability requirements are worked out on the level scale, even when it takes none |
| DreyfusLevel | `name`, `rank` (1 to 5), `description`, `observableSigns`, `exampleEvidence`, `version`, `trust` | One of a skill's five levels, with a second label for which (`Novice`, `AdvancedBeginner`, `Competent`, `Proficient`, `Expert`). `trust` is `provisional` or `established` |
| SkillProposal | `id`, `reason`, `status`, `rejectionReason`, `createdDate`, `resolvedDate` | A proposed change to one or more of a skill's levels. `status` is `screening`, `rejected`, `open`, `promoted` or `superseded` |
| SkillLevelRevision | `version`, `description`, `observableSigns`, `exampleEvidence`, `nextLevel`, `replacedDate` | A level's old content, kept when a proposal replaces it |
| Evidence | | A note or file backing up a person's level, shared with Topics (see the Topics graph) |

#### Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| HAS_LEVEL | Skill → DreyfusLevel | | A skill's five levels |
| NEXT_LEVEL | DreyfusLevel → DreyfusLevel | `description` | What it takes to reach the next level. Versioned with the level it starts from |
| SPECIALIZATION_OF | Skill → Skill | | A kind of a broader skill. Everyone with the narrower skill has a form of the broader one |
| REQUIRES_SKILL | DreyfusLevel → DreyfusLevel | `strength`, `reason` | A level needs a level of another skill |
| REQUIRES_TRAIT | DreyfusLevel → PersonalityTrait | `level`, `strength`, `reason` | A level takes a personality trait. `level` is where on the trait it pulls, above 0.5 for more of it |
| REQUIRES_ABILITY | DreyfusLevel → Ability | `level`, `strength`, `reason` | A level takes an ability. `level` is how much it takes on the ability's level scale, over 7 |
| REQUIRES_KNOWLEDGE | DreyfusLevel → BloomLevel | `strength`, `reason` | A level needs a topic, to the depth of that Bloom level |
| TAKES_SKILL | Occupation → DreyfusLevel | `level`, `importance` | An occupation that takes the skill to this level (see the Occupations graph) |
| ACHIEVED | Person → DreyfusLevel | `achievedOn`, `recordedAt`, `levelVersion` | A level they've reached, by their own account: `achievedOn` is the date they gave, `recordedAt` when they said it, and `levelVersion` the version they claimed against |
| GAVE_EVIDENCE, ABOUT | Person → Evidence → Skill | | Their evidence for their level |
| LIKES, DISLIKES, BORED_BY, INTIMIDATED_BY | Person → Skill | `intensity`, `reason`, `timestamp` | How they feel about it, at most one of each. `intensity` is how strongly, above 0 up to 1, and `timestamp` when they first said it. These stack: someone can like and dislike a skill for different reasons. They don't need to be on the skill |
| PRACTICES | Person → Skill | `hoursPerWeek`, `updatedAt` | How many hours a week they practice a skill they're on. 0 says they don't practice it now. It comes off with their levels |
| WANTS_TO_REACH | Person → DreyfusLevel | `setAt`, `by` | A level they want to reach, one per skill, and the date they want it by. It's reached once they have an ACHIEVED to it or a level above, and stays until they clear it |
| DOES_NOT_HAVE | Person → Skill | `date` | They've said they don't have it, so it isn't suggested to them. Placing themselves on it takes this back |
| ENDORSES | Person → DreyfusLevel or SkillProposal | `version`, `date` | They think a level's content, or a proposal, is right. On a level it records the version endorsed |
| OPPOSES | Person → SkillProposal | `date`, `reason` | They think a proposal is wrong |
| PROPOSED | Person → SkillProposal | | Who wrote a proposal |
| PROPOSES_CHANGE_TO | SkillProposal → DreyfusLevel | `baseVersion`, and the new content for the fields it changes | A level a proposal changes, and the version it was written against |
| HAS_REVISION | DreyfusLevel → SkillLevelRevision | | A level's earlier versions |
| REPLACED_BY | SkillLevelRevision → SkillProposal | | The proposal that replaced it |

#### Rules
- **Each skill exists once.** Other names for it are its `aliases`, not other nodes.
- **Every skill has its five levels from the moment it's created,** even as a stub, so anything can link to them
  straight away. A stub's levels have only a `name` and `rank`, and no NEXT_LEVEL.
- **Requirements carry up.** A requirement sits on the lowest level it applies to and holds for every level above.
  A higher level has its own requirement on the same node only when what it needs there changes.
- **No loops.** SPECIALIZATION_OF points only at a skill's most specific broader skills, and neither it nor
  REQUIRES_SKILL ever leads back to where it started.
- **An ACHIEVED per level reached.** The highest is the person's level in the skill now, and they're taken to have every
  level below it. Moving down a level corrects it, so the ACHIEVEDs above come off.
- **Claims remember their version.** An ACHIEVED whose `levelVersion` is below the level's `version` was made against
  criteria that have since changed.

#### Example
```cypher
(c:Skill {name: "Cooking", aliases: ["cookery"], status: "ready"})-[:HAS_LEVEL]->(cn:DreyfusLevel:Novice {name: "Cooking Novice", rank: 1, version: 1, trust: "provisional",
  description: "Follows recipes literally, step by step", observableSigns: ["Cooks a simple dish from a written recipe without help"]})
(c)-[:HAS_LEVEL]->(cp:DreyfusLevel:Proficient {name: "Cooking Proficient", rank: 4})
(cn)-[:NEXT_LEVEL {description: "Cook regularly and learn to read sensory cues"}]->(:DreyfusLevel:AdvancedBeginner)

(:Skill {name: "Sourdough Baking"})-[:SPECIALIZATION_OF]->(:Skill {name: "Baking"})-[:SPECIALIZATION_OF]->(c)

// every level of Cooking needs a Novice's Knife Skills, and from Proficient it needs Competent
(cn)-[:REQUIRES_SKILL {strength: 0.6, reason: "Chops ingredients safely"}]->(:DreyfusLevel:Novice {name: "Knife Skills Novice"})
(cp)-[:REQUIRES_SKILL {strength: 0.7, reason: "Preps quickly while juggling dishes"}]->(:DreyfusLevel:Competent {name: "Knife Skills Competent"})
(cn)-[:REQUIRES_TRAIT {level: 0.6, strength: 0.4, reason: "Follows a recipe through in order"}]->(:PersonalityTrait {name: "Orderliness"})
(cn)-[:REQUIRES_KNOWLEDGE {strength: 0.8, reason: "Cooks without making anyone ill"}]->(:BloomLevel:Remember {name: "Food Safety Remember"})

(lulu)-[:ACHIEVED {achievedOn: date("2024-03-01"), levelVersion: 1}]->(:DreyfusLevel:Expert {name: "Cooking Expert"})
(andrew)-[:PRACTICES {hoursPerWeek: 5}]->(c)
```

### Abilities Graph
A person's body is an important part of who they are. It affects the Skills they can have and the Ideas they can
understand, and influences their PersonalityTraits. The graph is more than skin, muscle and bone: it's everything from
the nervous system to abstract things like reaction time, and the conditions a person may have. It's very large but
mostly known, so most of it is seeded, and it changes little over time. It covers:

1. **Abilities,** seeded from the O\*NET content model: what a body and mind can do, such as Static Strength, Reaction
   Time and Near Vision.
2. **Measurements,** such as height and grip strength, with population norms and tests a person can do themselves.
3. **Body functions,** seeded from the WHO's ICF: what the body and mind do, such as memory or seeing.
4. **Anatomy,** seeded from the Foundational Model of Anatomy (FMA) and BodyParts3D: every part of the body, with a 3D
   model of it to explore.
5. **Conditions,** from Mondo and HPO, linked to the functions and parts they affect.

A person notes the impairments they have in functions and parts, and the conditions they have.

#### Abilities
An ability is a capacity of a person's body or mind that makes things easier or harder to learn, such as strength,
eyesight or memory. A skill is what someone learns with it: dexterity is an ability, and watch repair is a skill that
comes faster with it. Getting better at a skill means learning how, and getting better at an ability means changing the
body or mind, through training or not at all.

There are 46 abilities, from O\*NET (the Fleishman taxonomy), in four categories:

| Category | Count | Examples |
|---|---|---|
| Cognitive | 15 | Memorization, Deductive Reasoning, Selective Attention |
| Psychomotor | 10 | Manual Dexterity, Arm-Hand Steadiness, Reaction Time |
| Physical | 9 | Static Strength, Stamina, Gross Body Equilibrium |
| Sensory | 12 | Near Vision, Night Vision, Hearing Sensitivity |

Each ability has O\*NET's level scale, from 0 to 7: an amount, set by its examples at fixed points on it. Stamina's are
1 "Walk 1/4 mile", 4 "Climb 6 flights of stairs" and 6 "Run 10 miles". What a skill level or an occupation takes is a
level on this scale, kept over 7. The occupations O\*NET rates on its abilities (see the Occupations graph), with the
level and importance it gave each one, are the references a skill's requirements are grounded in.

The cognitive abilities carry a second label, `Cognitive`. A person's place on an ability is a percentile, as with
personality traits, with a confidence. It's worked out from what they've recorded: the latest reading of each
measurement that shows the ability, weighted by how much that measurement says about it. An impairment in a body function the
ability needs, or in a part that serves one, is noted beside it and leaves the place as it is. O\*NET's data is CC BY 4.0, and asks for credit wherever it's shown.

#### Measurements
A measurement is something about a body with a number and a unit, such as height, grip strength or resting heart rate.
There are 50. Fifteen are from NHANES, the US national health survey: body size (height, weight, BMI, waist and hip
circumference, upper arm and leg length), vitals (resting heart rate, blood pressure), strength and fitness (grip
strength, VO2 max, body fat) and the senses (hearing threshold, visual acuity). Visual acuity can also be measured with
the app's eye chart, on a screen sized with a bank card.

Eight are **self-tests**, which a person takes themselves. Four are done at home, following written steps: sit and
reach, vertical jump, push-ups, and standing on one leg with the eyes closed. Four run in the app: reaction time,
choice reaction time, digit span and trail making. Their norms come from published surveys and studies, each named in its `source`:
the Canadian Health Measures Survey, the Canadian Society for Exercise Physiology, and studies of balance, reaction
time, memory and trail making.

Twenty-seven are the Atlas's **own tests**, each for one ability. Six are done at home, following written steps, with
a stopwatch in the app, or a countdown for one of how many in a set time: plank hold (trunk strength), coin transfer
(manual dexterity), coin turning (finger dexterity), plate tapping (speed of limb movement), hexagon jump (gross body
coordination) and bend, twist and touch (dynamic flexibility). The rest run in the app:
- reasoning: matrix puzzles and number series (inductive reasoning), shape rotation and paper folding (visualization),
  perspective taking (spatial orientation) and syllogisms (deductive reasoning);
- attention and perception: symbol matching (perceptual speed), distracting arrows (selective attention), card sorting
  (category flexibility), broken words (speed of closure) and hidden shapes (flexibility of closure);
- coordination: tapping (wrist-finger speed), tracking (control precision), timing (rate control), two-hand steering
  (multilimb coordination) and track and count (time sharing);
- the senses: a reading chart (near vision), odd color out (visual color discrimination) and side vision (peripheral
  vision);
- ideas: design fluency (fluency of ideas), how many different designs of four lines joining five dots a person makes
  in a minute, and brick uses (originality), typed answers that the api scores. An LLM keeps the genuine uses; each
  use is then embedded and scored by how far it is from a brick itself and from the uses people give most often, on
  the person's three most unusual.

The app's items are generated from fixed seeds, so everyone takes the same test. They're all compared with Atlas users
(`atlasNorms`): their norms are worked out from everyone's latest reading whenever a reading of one is added or
removed, by age group, once a group has at least 100 people, with smaller groups joined to the next.

Each measurement has **norms**: the value at each of a list of percentiles, for a sex (male, female or all) and an age
band. A person records the raw value, and their percentile is worked out when it's read, against the norm for
their sex for norms and their age on the day they measured it. Someone who hasn't given a sex for norms is compared
with everyone. `better` says which way is good: `higher` (grip strength), `lower` (resting heart rate) or `neither`
(height, where a percentile only says where someone sits).

A measurement that shows an ability links to it: grip strength shows Static Strength, VO2 max shows Stamina, and the
reaction time test shows Reaction Time. `confidence` says how much one reading says about the ability.

#### Body functions
The WHO's International Classification of Functioning, Disability and Health (ICF) names every body function, such as
memory functions or visual acuity functions. There are 346, each with a name, a description, what it includes and
excludes, and the group it's in. Narrower ones are part of broader ones: Short-term memory is part of Memory functions.

Body functions underlie the abilities they're the basis of, so an impairment in visual acuity functions can hold back
Near Vision and Far Vision, and measurements measure the function they're a reading of. The ICF is (c) World Health
Organization, CC BY-ND 3.0 IGO: names stay as WHO wrote them, and WHO is credited wherever they're shown.

#### Anatomy
Every part of the body BodyParts3D has a 3D model of, 3,432 of them from whole systems down to single muscles, bones,
vessels and nerves, and the main parts it has no model of, such as the uterus, the thyroid gland and the knee joint, 56
of them. Each has its name, definition and other names from the Foundational Model of Anatomy (FMA), the reference
ontology of human anatomy, and the FMA id, which is its identity. A part belongs to the wholes it's part of (the left
femur is part of the skeleton of the left lower limb) and is a kind of the broader parts it's a type of (the left femur
is a femur, which is a long bone). Parts serve the body functions they carry out: the lung serves respiration
functions. Measurements measure the parts they're a reading of: grip strength measures the hand.

What's linked to a part counts for the parts it's made of and the parts it belongs to: asthma affects the lung, so it
affects the left lung, and the lung's conditions show on the respiratory system too. Conditions, measurements and
impairments also reach a part through the functions it serves.

A part with a model is drawn with one or more meshes of the 3D body, and the meshes sit on layers: skin, skeleton,
muscles, organs, nervous system, and heart and vessels. FMA is CC BY 3.0, and BodyParts3D is (c) The Database Center
for Life Science, CC BY 4.0; both are credited wherever they're shown.

#### Impairments
A person notes an **impairment** in a body function or part with how much: `mild`, `moderate`, `severe` or `complete`.
An impairment in a part can also say how it has changed: `total_absence`, `partial_absence`, `additional_part`,
`aberrant_dimensions`, `discontinuity`, `deviating_position` or `qualitative_change`. No impairment means none noted.
Impairments are private to the person.

#### Conditions
A condition is something a person has that affects their body or mind: a disease from the Mondo Disease Ontology, such
as asthma or type 2 diabetes, or a feature from the Human Phenotype Ontology (HPO), such as joint hypermobility or
tinnitus. Each has its name, definition and other names as the ontology has them, and the ontology's id, which is its
identity. 262 common ones are seeded, and a person can add any other human disease from Mondo or phenotypic abnormality
from HPO, which is looked up in EBI's Ontology Lookup Service.

A condition is a kind of the nearest broader conditions in the graph, as the ontology arranges them (Alzheimer disease
is a kind of dementia), and affects the body functions and parts it acts on (asthma affects respiration functions
and the lung). The seeded conditions' links to the body are chosen by hand, and an LLM chooses them for the ones people
add.

A person notes that they **have** a condition, optionally how much it affects them (`mild`, `moderate` or `severe`),
whether a professional diagnosed it, and whether it's under control. Conditions are private to the person. Mondo is
CC BY 4.0, and HPO's terms stay as HPO wrote them, with HPO credited wherever they're shown.

#### Nodes

| Label | Key properties | What it is |
|---|---|---|
| Ability | `id`, `name` (unique), `onetId`, `category`, `group`, `description`, `examples`, `anchorLevels`, `practice` | One of the 46 abilities. `category` is `Cognitive`, `Psychomotor`, `Physical` or `Sensory`, and `group` is O\*NET's group within it, such as "Fine Manipulative Abilities". `examples` are O\*NET's level anchors, from things that take a little of the ability to things that take a lot, and `anchorLevels` is where each sits on the level scale, over 7, in the same order. Cognitive abilities have a second label, `Cognitive`. `practice` is how much practice changes the ability: `a lot`, `some` or `little` |
| AbilityTip | `id`, `kind`, `text` | How a person can work on an ability, written for the Atlas. `kind` is `practice`, for what to do, or for an ability practice barely changes how to correct, protect or make up for it; or `impairment`, for working on it around an impairment in what it needs |
| Characteristic | `id`, `name` (unique), `order`, `question`, `choices` | A fact about a body that's one of a few choices rather than a number: sex, handedness, eye color, hair color or blood type. Sex also decides who a person's readings are compared with: people of that sex and their age, or everyone their age when they haven't said. `question` is what Atlas asks, `choices` what can be answered, and `order` the order they're asked in |
| Measurement | `id`, `name` (unique), `unit`, `better`, `group`, `min`, `max`, `description`, `confidence`, `test`, `timer`, `atlasNorms`, `protocol`, `source` | One of the 55 measurements. `better` is `higher`, `lower` or `neither`, `group` is `Body`, `Vitals`, `Fitness`, `Senses`, `Reflexes`, `Attention` or `Reasoning`, and `min` and `max` are the lowest and highest readings that can be recorded. `confidence` is how much a reading says about the abilities it shows, 0 to 1. `test` is `home` for a self-test done at home, with its steps in `protocol`, or the test the app runs (`simple_reaction`, `choice_reaction`, `digit_span`, `trail_making`, `matrices`, `series`, `rotation`, `paper_folding`, `perspective`, `syllogisms`, `symbols`, `flanker`, `cards`, `broken_words`, `hidden_shapes`, `tapping`, `tracking`, `timing`, `steering`, `track_count`, `near_chart`, `colors`, `side_vision`, `designs`, `uses`, `problems`, or `eye_chart` for visual acuity), and missing on the others. `timer` is the seconds a home test of how many in a set time counts down. `atlasNorms` is true for a test compared with Atlas users. `source` is where its norms come from |
| MeasurementNorm | `sex`, `ageFrom`, `ageTo`, `percentiles`, `values`, `fromAtlas`, `people` | The value at each percentile for a sex (`male`, `female` or `all`) and age band. `ageTo` is missing on the oldest band. `percentiles` and `values` are parallel lists, and the percentiles can differ between measurements. `fromAtlas` is true on a norm worked out from Atlas users, with how many `people` it's from; the norms seed keeps these |
| BodyFunction | `id`, `code` (unique), `name`, `description`, `includes`, `excludes`, `group`, `subgroup`, `sourceUri` | One of the body functions. `group` is the group it's under, such as "Mental functions", and `subgroup` the group under that, where there is one. `code` and `sourceUri` are the ICF code and the WHO's permanent URI for it, which the seed matches on |
| BodyPart | `id`, `fmaId` (unique), `name`, `definition`, `synonyms`, `elements`, `major` | A part of the body. `fmaId` is its FMA id, such as `FMA7088`, and `elements` the meshes of the 3D body it's drawn with, empty for a part with no model. `major` marks the parts conditions are linked to: organs (which include bones, muscles, joints and named vessels), systems and regions, without the left and right copies of a part |
| Condition | `id`, `sourceId` (unique), `source`, `name`, `description`, `synonyms`, `everyday`, `plainName`, `checklist`, `checklistOrder`, `ancestors`, `sourceUri`, `addedAt`, `linkedAt` | A disease or feature. `sourceId` is the ontology's id, such as `MONDO:0004979` or `HP:0001382`, `source` is `Mondo` or `HPO`, and `sourceUri` is the ontology's permanent URI for it. `synonyms` are its other names, `everyday` the everyday names and abbreviations people search for it by, and the common ones a person picks from a checklist have a `plainName` they show by, such as "Bad knee", a `checklist` group, such as `Seeing`, and a `checklistOrder` among all of them. `ancestors` are the ids of every class above it in its ontology, which places it among the other conditions. `addedAt` is on the ones people have added, and `linkedAt` on those once atlas-jobs has worked out the body functions and parts they affect |

A Person also carries Atlas's summary of everything they've added to Abilities, once they've asked for one: `abilitiesSummary`, a JSON
string with a headline, an overview, a paragraph per area of abilities, strengths, what's worth working on and working
around their conditions, `abilitiesSummaryAt`, and `abilitiesSummaryInput`, what it was written from, which tells when
it's stale. `abilitiesSummaryAskedAt` and `abilitiesSummaryFailedAt` are when they last asked for one and when one last
couldn't be written, and `abilitiesSummaryCharged` is whether a credit was spent on the last one asked for and is still
spent.


#### Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| HAS_ABILITY | Person → Ability | `value`, `confidence`, `basis`, `updatedAt` | Where they sit among people on the ability, from 0 to 1 with 0.5 typical, and how sure we are of it, worked out from their readings and impairments whenever those change. `basis` names what it came from. No relationship means unmeasured, not average |
| HAS_TIP | Ability → AbilityTip | | A tip on working on the ability, one of each kind |
| REQUIRES_ABILITY | DreyfusLevel → Ability | `level`, `strength`, `reason` | A skill level that takes the ability, `level` on the level scale over 7 (see the Skills graph) |
| HAS_NORM | Measurement → MeasurementNorm | | A measurement's norms |
| MEASURES | Measurement → Ability | | An ability the measurement shows |
| HAS_CHARACTERISTIC | Person → Characteristic | `value`, `setAt` | Their answer, one of its `choices`. No relationship means they haven't said |
| HAS_MEASUREMENT | Person → Measurement | `id`, `value`, `measuredOn`, `recordedAt`, `answers` | One reading, in the measurement's unit. A person has one per reading, and the latest `measuredOn` is their current value. `answers` is what they typed, on a reading of a test of typed answers |
| SUBFUNCTION_OF | BodyFunction → BodyFunction | | A narrower function, a kind or part of a broader one (Short-term memory → Memory functions) |
| SUBPART_OF | BodyPart → BodyPart | | A part of a larger whole (Left femur → Skeleton of left lower limb) |
| PART_SUBTYPE_OF | BodyPart → BodyPart | | A kind of a broader part (Left femur → Femur → Long bone) |
| UNDERLIES | BodyFunction → Ability | | An ability the function is the basis of |
| CORRESPONDS_TO | BodyFunction → PersonalityDomain or PersonalityTrait | `opposite` | A Big Five domain or trait the temperament and personality function matches, or the low end of when `opposite` (Psychic stability → Neuroticism, opposite) |
| MEASURES | Measurement → BodyFunction | | The function the measurement is a reading of |
| MEASURES | Measurement → BodyPart | | A part the measurement is a reading of (Grip Strength → Hand) |
| HAS_IMPAIRMENT | Person → BodyFunction or BodyPart | `extent`, `change`, `updatedAt` | An impairment they've noted. `extent` is how much, `mild` to `complete`, and `change`, on a part only, how it has changed |
| SUBTYPE_OF | Condition → Condition | | A condition that's a kind of a broader one (Alzheimer disease → dementia) |
| AFFECTS | Condition → BodyFunction or BodyPart | | A function or part the condition acts on |
| SERVES | BodyPart → BodyFunction | | A function the part carries out (Lung → Respiration functions) |
| COVERS | Topic → BodyPart | | A topic to learn more about the part in, on systems and organs (Cardiology → Cardiovascular system) |
| HAS_CONDITION | Person → Condition | `severity`, `diagnosed`, `managed`, `updatedAt` | A condition they've noted. `severity` is `mild`, `moderate` or `severe` when they've said, `diagnosed` whether a professional diagnosed it, and `managed` whether it's under control |
| STRAINS | WorkDemand → BodyFunction or BodyPart | | A physical demand of work that wears on the function or part (see the Occupations graph) |

#### Example
```cypher
(s:Ability {name: "Static Strength", onetId: "1.A.3.a.1", category: "Physical", group: "Physical Strength Abilities",
  description: "The ability to exert maximum muscle force to lift, push, pull, or carry objects.",
  examples: ["Push an empty shopping cart", "Pull a 40-pound sack of fertilizer across the lawn", "Lift 75-pound bags of cement onto a truck"]})
(m:Ability:Cognitive {name: "Memorization", category: "Cognitive", group: "Memory"})

// Andrew is unusually strong, and has an ordinary memory
(andrew)-[:HAS_ABILITY {value: 0.85, confidence: 0.7}]->(s)
(andrew)-[:HAS_ABILITY {value: 0.5, confidence: 0.4}]->(m)

// every level of Cooking takes a fairly steady pair of hands
(:DreyfusLevel:Novice {name: "Cooking Novice"})-[:REQUIRES_ABILITY {level: 0.6, strength: 0.4, reason: "Chops and pours without spilling"}]->(:Ability {name: "Arm-Hand Steadiness"})

// grip strength shows Static Strength, and its norm for men in their twenties puts the median at 48.1 kg
(g:Measurement {name: "Grip Strength", unit: "kg", better: "higher"})-[:MEASURES]->(s)
(g)-[:HAS_NORM]->(:MeasurementNorm {sex: "male", ageFrom: 18, ageTo: 29,
  percentiles: [1, 3, 5, ..., 50, ..., 97, 99], values: [29.0, 32.7, 34.3, ..., 48.1, ..., 67.2, 73.5]})

// Andrew squeezed 55 kg at 27, which is about the 76th percentile for men his age
(andrew)-[:HAS_MEASUREMENT {value: 55.0, measuredOn: date("2026-10-30")}]->(g)

// visual acuity functions underlie Far Vision, and visual acuity is a reading of them. Lulu is moderately short-sighted
(va:BodyFunction {code: "b2100", name: "Visual acuity functions", group: "Sensory functions and pain"})-[:UNDERLIES]->(:Ability {name: "Far Vision"})
(va)-[:SUBFUNCTION_OF]->(:BodyFunction {code: "b210", name: "Seeing functions"})
(:Measurement {name: "Visual Acuity"})-[:MEASURES]->(va)
(lulu)-[:HAS_IMPAIRMENT {extent: "moderate"}]->(va)

// myopia affects visual acuity functions and the eyeball. Lulu was diagnosed, and glasses keep it under control
(my:Condition {sourceId: "MONDO:0001384", source: "Mondo", name: "myopia"})-[:AFFECTS]->(va)
(my)-[:AFFECTS]->(eye:BodyPart {fmaId: "FMA12513", name: "Eyeball"})
(:BodyPart {fmaId: "FMA58301", name: "Retina"})-[:SUBPART_OF]->(eye)
(eye)-[:SERVES]->(:BodyFunction {code: "b210", name: "Seeing functions"})
(lulu)-[:HAS_CONDITION {severity: "moderate", diagnosed: true, managed: true}]->(my)

// Andrew is double-jointed
(andrew)-[:HAS_CONDITION {diagnosed: false, managed: false}]->(:Condition {sourceId: "HP:0001382", source: "HPO", name: "Joint hypermobility"})
```

### Occupations Graph
An occupation is a kind of work people do for a living, such as Registered Nurses or Software Developers. Each one is
a profile of what the work takes across the Atlas: the abilities, the knowledge, the skills and the personality. Set
beside a person's own profile, it shows how far they are from doing that work, which makes the occupations a map of who
a person could become.

Most occupations are O\*NET's, the U.S. Department of Labor's database of work, seeded from O\*NET 30.0: the 894 O\*NET
rates on its abilities. Their ratings are from O\*NET's job analysts and from people who do the work. People add the
work O\*NET doesn't have, and the Atlas works out what each takes, with the same relationships and scales, from the
O\*NET occupations most like it.
O\*NET's data is CC BY 4.0, and asks for credit wherever it's shown. How the seed is made is in
`application/database/onet_import/README.md`, and how far a person is from an occupation is worked out in
`documentation/architecture/occupations.md`.

#### What an occupation takes
O\*NET rates each occupation on four kinds of thing, and each is a part of the Atlas:

| O\*NET rates | Count | In the Atlas | How |
|---|---|---|---|
| Abilities | 46 | Abilities | The level on the ability's level scale, over 7, and the importance |
| Knowledge areas | 33 | Topics | The Bloom level of each topic it takes, from the level O\*NET rates |
| Skills | 35 | Skills | The Dreyfus level of each skill it takes, from the level O\*NET rates |
| Work styles | 16 | Personality traits | The importance of the trait each work style is |

Levels are on O\*NET's scale from 0 to 7, and importance on its scale from 1 (not important) to 5 (extremely
important). Both are kept from 0 to 1. A knowledge area or skill rated at least "important", 3 of 5, is one the
occupation takes, at the level its rating comes to: O\*NET's level over 7, as a share of the 6 Bloom levels or 5 Dreyfus
levels, to the nearest. A level of 0.64 is Analyze in a topic, and Competent in a skill.

Which topic, skill or trait each of O\*NET's knowledge areas, skills and work styles is, is chosen by hand. A knowledge
area can be more than one topic: Law and Government is Law and Government. A work style can be a trait's low end: Stress
Tolerance is low Vulnerability, and Self-Control is low Anger.

#### Occupations people add
Someone can add work O\*NET doesn't have. Its title is unique, as O\*NET's are, and it has no `onetSoc`. While the
Atlas works out what it takes it's `filling`, and its four parts arrive one by one: its abilities and physical demands,
its knowledge, its skills and its personality. Once all four are in, it's `ready`, and it's one of the occupations a
person is compared with.

What an added occupation takes is on the same relationships and scales as O\*NET's. Its knowledge and skills are at the
Bloom and Dreyfus levels it takes, with `level` the share of those levels, and its abilities and demands are rated on
O\*NET's own scales.

#### What the work is like for the body
O\*NET also rates how often each occupation's work has people in 19 physical demands, from its Work Context: positions
such as standing, kneeling or using the hands, surroundings such as loud noise or very hot or cold temperatures, and
hazards such as high places. Each demand is a node, and an occupation links to every one it's rated on with how often,
from 1 (never) to 5 (continually, or every day), kept from 0 to 1.

Each demand strains the body functions and parts it wears on: standing strains the lower limbs, knees and feet, and
noise strains hearing. The links are chosen by hand. A person's impairments and conditions in what a frequent demand
strains are set beside it for them: an impairment in their left knee is in a knee, which kneeling strains.


| Label | Key properties | What it is |
|---|---|---|
| Occupation | `id`, `onetSoc` (unique), `title` (unique), `description`, `alternateTitles`, `vector`, `status`, `createdDate`, `abilitiesAt`, `knowledgeAt`, `skillsAt`, `personalityAt` | A kind of work. `onetSoc` is its O\*NET-SOC code, on O\*NET's, and `vector` is an embedding of its title, description and alternate titles, which skills and occupations find it by. `status` is `filling` while the Atlas works out what an added one takes, then `ready`, or `failed` when a part couldn't be. Each of its four parts, `abilities`, `knowledge`, `skills` and `personality`, has `<part>At` when it's worked out, or `<part>FailedAt`. `createdDate` is when someone added it |
| WorkDemand | `id`, `onetId` (unique), `name`, `group` | One of the 19 physical demands of work. `onetId` is its O\*NET element id, and `group` is `position`, `environment` or `hazard` |

#### Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| TAKES_ABILITY | Occupation → Ability | `level`, `importance` | What the occupation takes of the ability: `level` on the level scale over 7, and `importance` from 0 to 1 |
| TAKES_KNOWLEDGE | Occupation → BloomLevel | `level`, `importance` | A topic the occupation takes, to the depth of that Bloom level. `level` is O\*NET's, over 7 |
| TAKES_SKILL | Occupation → DreyfusLevel | `level`, `importance` | A skill the occupation takes, to that Dreyfus level. `level` is O\*NET's, over 7 |
| TAKES_TRAIT | Occupation → PersonalityTrait | `importance`, `opposite` | How important the trait is to the work, or its low end when `opposite` |
| HAS_DEMAND | Occupation → WorkDemand | `frequency` | How often the work has people in the demand, from 0 (never) to 1 (continually, or every day) |
| STRAINS | WorkDemand → BodyFunction or BodyPart | | A function or part the demand wears on |
| PERFORMED_IN | Skill → Occupation | | The occupation whose work is doing the skill, which the skill's ability requirements were grounded in |

#### Example
```cypher
(nurse:Occupation {onetSoc: "29-1141.00", title: "Registered Nurses"})

// nursing takes good near vision, a knowledge of medicine deep enough to analyze, reading people well, and care for
// others that holds up under stress
(nurse)-[:TAKES_ABILITY {level: 0.554, importance: 0.72}]->(:Ability {name: "Near Vision"})
(nurse)-[:TAKES_KNOWLEDGE {level: 0.639, importance: 0.84}]->(:BloomLevel:Analyze {name: "Medicine Analyze"})
(nurse)-[:TAKES_SKILL {level: 0.626, importance: 0.78}]->(:DreyfusLevel:Competent {name: "Social Perceptiveness Competent"})
(nurse)-[:TAKES_TRAIT {importance: 0.873, opposite: false}]->(:PersonalityTrait {name: "Altruism"})
(nurse)-[:TAKES_TRAIT {importance: 0.873, opposite: true}]->(:PersonalityTrait {name: "Vulnerability"})

// someone added drone piloting, and the Atlas is still working out its skills and personality
(:Occupation {title: "Drone Pilots", status: "filling", abilitiesAt: datetime(), knowledgeAt: datetime()})

// nurses are on their feet about half the time, which wears on the knees
(nurse)-[:HAS_DEMAND {frequency: 0.502}]->(standing:WorkDemand {name: "Standing", group: "position"})
(standing)-[:STRAINS]->(:BodyPart {name: "Knee joint"})
```

### Achievements Graph
An achievement is something noteworthy a person did: an award, a certification, a publication, a patent, a promotion,
or a result they can point to. Each one stands on what it shows about them, so it demonstrates the skills and topics it
shows they have. Where a person's level in a skill or topic is what they say they can do, an achievement is something
they did with it.

Achievements come from importing a resume (`documentation/architecture/resume_import.md`). The person confirms each one,
and it demonstrates the skills and topics it shows that they added from the same resume. A person's achievements show
on their profile, on its Achievements tab, the most recent first, and Atlas's overall summary of them draws on them as
what their skills and knowledge have produced.

#### Nodes and relationships
| Node / relationship | Properties | What it is |
|---|---|---|
| `(:Achievement)` | `id`, `title`, `description`, `year`, `source`, `createdAt` | One thing the person achieved. `title` is short and in sentence case, `description` is a sentence on what they did and what came of it, `year` is when, if they said, and `source` is where it came from (`resume`) |
| `(:Person)-[:HAS_ACHIEVEMENT]->(:Achievement)` | | The person achieved it. A person's achievements have different titles, in any case: adding one with a title they have already adds to that one |
| `(:Achievement)-[:DEMONSTRATES]->(:Skill)` | | It shows the person has the skill |
| `(:Achievement)-[:DEMONSTRATES]->(:Topic)` | | It shows the person knows the topic |

`id` is unique (migration `020_achievements.cypher`).

#### Example
```cypher
(dev:Person)-[:HAS_ACHIEVEMENT]->(award:Achievement {
  id: "6c1f...", title: "Northwind 2022 Engineering Excellence Award",
  description: "Won Northwind Analytics' internal Engineering Excellence Award for building the real-time inventory pipeline.",
  year: 2022, source: "resume", createdAt: datetime()
})
(award)-[:DEMONSTRATES]->(:Skill {name: "Apache Spark"})
(award)-[:DEMONSTRATES]->(:Skill {name: "Data Pipeline Development"})
(award)-[:DEMONSTRATES]->(:Topic {name: "Distributed Computing"})
```

# Beyond The Individual
The following sub-graphs are how people interact together and with their environment. It is less related to their individuality and more how they fit into society and their environment. The Social graph is documented below, and the rest are planned

### Social Graph
The Social graph is the people in a person's life and how they know them: friends, family and the people they work
with, and where each has worked. People come in from an export of their contacts or one by one (see
`documentation/architecture/social.md`).

Everyone is a Person, once, however many people know them. Someone who isn't on the Atlas is a stub: a Person without
a `username`, with `id`, `name` and `createdAt`, and the emails, phones and LinkedIn profile they're reached at on their
PersonConfig. A stub holds what was imported or added about them, and everyone who has them in their people shares it.
They're matched on those, and an account on its own `email` and `phone`, so two people who both have them in their
contacts have the same Person. When they make an account with an email or phone their stub has, the stub becomes their
account and what they set replaces what was imported.

A person's people, the links they drew and the jobs they recorded are seen by anyone when their profile is public, and
only by them when it's private.

#### Nodes

| Label | Key properties | What it is |
|---|---|---|
| Organization | `id` (unique), `key` (unique), `name`, `createdAt` | Somewhere people work. `key` is its name without case, punctuation or a legal ending, so Acme, Inc. and ACME are one |

A stub's PersonConfig has:

| Property | Meaning |
|---|---|
| `emails` | The emails they're reached at, lowercased |
| `phones` | The phones they're reached at, in +E.164 where they can be |
| `linkedin` | Their LinkedIn profile, as `https://www.linkedin.com/in/<name>` |

#### Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| HAS_CONTACT | Person → Person | `note`, `source`, `addedAt`, `updatedAt` | Someone in their people. `note` is theirs about them, and `source` is where they came from: `manual`, `linkedin`, `vcard` or `google` |
| PARTNER_OF | Person → Person | `id`, `by`, `closeness`, `since`, `note`, `source`, `updatedAt` | They're partners |
| FAMILY_OF | Person → Person | the same | They're family |
| FRIEND_OF | Person → Person | the same | They're friends |
| ACQUAINTANCE_OF | Person → Person | the same | They're acquaintances |
| COLLEAGUE_OF | Person → Person | the same | They know each other through work |

Each of these goes both ways, so which end a link starts at carries no meaning.
| WORKED_AT | Person → Organization | `id`, `by`, `title`, `from`, `to`, `source`, `createdAt`, `updatedAt` | Somewhere they worked, as `by` says. `to` is missing while it's where they work now |

`by` is the id of the person who drew the link. `closeness` is from 1 to 5, and `since`, `from` and `to` are a year, a
month or a day (`2019`, `2019-03`, `2019-03-12`).

#### Rules
- **One Person each.** An email, phone or profile reaches one Person, and adding someone at one that reaches a Person
  adds that Person.
- **A stub is shared until it's claimed.** Anyone with a stub in their people can change its name, emails, phones and
  profile. An account's are its own.
- **A stub is named by whoever adds it.** Adding a stub, by hand or from an import, gives it the name that person
  confirmed. Claiming it gives it the account's name.
- **Links are one per kind.** A person draws at most one link of each kind between two people, either way round, and
  drawing another of that kind replaces it. Two people can be friends and colleagues at once.
- **Links stay within their people.** A link's ends are the person who drew it or people in their people, and taking
  someone out of their people takes away every link they drew to them.

`Organization.id` and `Organization.key` are unique, and every link's `id` and `by` are indexed (migration
`029_social.cypher`).

#### Example
```cypher
// Andrew's mother isn't on the Atlas. Lulu works with Andrew
(mom:Person {id: "3f0a...", name: "Mom", createdAt: datetime()})-[:HAS_CONFIG]->(:PersonConfig {phones: ["+15551234567"]})
(andrew)-[:HAS_CONTACT {source: "vcard"}]->(mom)
(andrew)-[:FAMILY_OF {id: "8d2c...", by: andrew.id, since: "1993"}]->(mom)
(andrew)-[:HAS_CONTACT {source: "linkedin", note: "met at the 2021 offsite"}]->(lulu)
(andrew)-[:COLLEAGUE_OF {id: "c71e...", by: andrew.id, closeness: 3, since: "2021-03-12"}]->(lulu)

// both work at Northwind, as Andrew says
(northwind:Organization {key: "northwind analytics", name: "Northwind Analytics"})
(andrew)-[:WORKED_AT {id: "1b9f...", by: andrew.id, title: "Data Engineer", from: "2020-06"}]->(northwind)
(lulu)-[:WORKED_AT {id: "a40d...", by: andrew.id, title: "Engineering Manager"}]->(northwind)
```

#### Organizations as accounts
An organization can hold an account on the data API (`documentation/architecture/data_api.md`), which it pays for per
call. A person asks for one for an Organization, which is `pending` until an admin approves it as `verified` or declines
it. The person who asked owns it, and its members are linked by `MEMBER_OF`, apart from where anyone says people worked.

| Property on Organization | Meaning |
|---|---|
| `status` | `pending`, `verified` or `declined`, once someone has asked for an account. Missing for the rest |
| `requestedAt`, `verifiedAt` | When it was asked for, and approved |
| `stripeCustomerId`, `stripeSubscriptionItemId` | Who it is at Stripe, and the metered price it's billed on, once billing is set up |

| Label | Key properties | What it is |
|---|---|---|
| OrganizationKey | `id` (unique), `hash` (unique, SHA-256 of the key), `name`, `prefix`, `createdAt`, `lastUsedAt` | A key the organization calls the data API with. The key itself is shown once |
| Usage | `id` (unique, `<key id>@<hour>`), `hour` (the hour's start), `calls`, `reportedAt` (when it was sent to Stripe) | How many calls a key made in an hour, for billing (`documentation/architecture/metering.md`) |

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| MEMBER_OF | Person → Organization | `role` (`owner` or `member`), `since` | Someone who can act for the organization's account |
| HAS_API_KEY | Organization → OrganizationKey | | One of its keys. Revoking a key deletes it, and its Usage stays with the organization |
| USED | OrganizationKey → Usage | | The key's calls in an hour |
| HAD_USAGE | Organization → Usage | | Every hour of the organization's calls, kept when a key is revoked |

`OrganizationKey.id`, `OrganizationKey.hash` and `Usage.id` are unique, and `Usage.reportedAt` and `Organization.status` are indexed (migration
`033_data_api.cypher`).

```cypher
(northwind)-[:HAS_API_KEY]->(k:OrganizationKey {name: "Analytics team", prefix: "atlas_co_8Rk2", createdAt: datetime()})
(lulu)-[:MEMBER_OF {role: "owner", since: datetime()}]->(northwind {status: "verified"})
(northwind)-[:HAD_USAGE]->(u:Usage {hour: datetime("2026-12-03T14:00:00Z"), calls: 347})<-[:USED]-(k)
```

### Things Graph

### Events Graph

### Places Graph

### Works Graph

## How The Graphs Interact
