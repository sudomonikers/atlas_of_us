# Atlas Jobs

The Atlas of Us job worker. The api invokes it asynchronously with slow work, as `{"kind": "...", "job": {...}}`
carrying everything the job needs.

It also reacts to events from the `atlas-events` bus (`infrastructure/events.tf`). Every job that reacts to an event has
its own rule, named `<event>-<module>`, which invokes the worker with `{"handler": "<event>-<module>", "event": {...}}`,
and the handler name picks the handler in `src/events/mod.rs`. Handlers publish to the bus named by `EVENT_BUS_NAME`, or
to a local atlas-jobs at `EVENT_BUS_URL`, and log the event when neither is set. `documentation/architecture/events.md` walks through adding a new event or a job that reacts to one.

The code is laid out the same way:

| Where | What's in it |
|---|---|
| `src/main.rs` | Sends each invocation to `events` when it names a handler, and to `jobs` otherwise |
| `src/bedrock.rs` | Calls to Claude on Bedrock, shared by everything, with retries and the budget cutoff |
| `src/ideas.rs` | The Idea resolver, which the topic fill runs on the Ideas it names |
| `../atlas-shared/` | Code shared with the api: the event bus, the skills and topics resolvers, and the fast model and embeddings they call |
| `src/jobs/` | The jobs the api queues, one file each, picked by `kind` in `mod.rs` |
| `src/events/` | One folder per event, such as `skill_filled/`, with one file per module that reacts to it, such as `personality.rs` for `SkillFilled-Personality`. `mod.rs` picks the handler by name and builds the bus |

| handler | what it does |
|---|---|
| `SkillFillRequested-Skills` | Fills a `filling` skill (`events/skill_fill_requested/skills.rs`). One Bedrock call writes its five Dreyfus levels, then the skill is `ready` and `SkillFilled` is published. A fill that fails sets the skill to `failed` and publishes `SkillFillFailed`. A skill that isn't `filling` is left as it is. |
| `SkillFilled-Skills` | Links a filled skill's levels to the levels of the skills they need (`events/skill_filled/skills.rs`). One Bedrock call names each prerequisite, the level of it needed, its `strength` and `reason`, on the lowest level it applies to. The resolver finds each one we have and creates a stub (never filled) for each one we don't, and the job writes them as `REQUIRES_SKILL`, checking after each write and taking it out again if it made a loop. A skill that isn't `ready`, or already has prerequisites, is left as it is. |
| `SkillFilled-Topics` | Links a filled skill's levels to the topics they need knowledge of (`events/skill_filled/topics.rs`). One Bedrock call names each topic, the `bloom` level of it needed, its `strength` and `reason`, on the lowest level it applies to. The topic resolver finds each one we have and creates a stub (never filled) for each one we don't, and the job writes them as `REQUIRES_KNOWLEDGE` from the skill's level to the topic's Bloom level. A skill that isn't `ready`, or already needs topics, is left as it is. |
| `TopicFillRequested-Topics` | Fills a `filling` topic (`events/topic_fill_requested/topics.rs`). One Bedrock call writes its six Bloom levels and names its Ideas with the Ideas each requires. The Idea resolver finds each Idea we already have, then the levels, the Ideas and their `REQUIRES_KNOWLEDGE` links are written, the topic is `ready`, and any link that made a loop is taken out again. It publishes `IdeaCreated` for each new Idea and `TopicFilled`. A fill that fails sets the topic to `failed` and publishes `TopicFillFailed`. A topic that isn't `filling` is left as it is. |
| `TopicFillRequested-Quiz` | Writes the questions a topic is tested with (`events/topic_fill_requested/quiz.rs`), alongside its fill. One Bedrock call reads the topic, its other names and its broader topics, and writes a multiple-choice question on each of its Remember, Understand and Apply levels, each worked through and checked, with its right answer, three wrong choices and an explanation. A question with the same choice twice fails the run. The right answer is put in at a random place among the choices, and each question is written as a `QuizQuestion` that `TESTS` its level. A topic that already has questions is left as it is. |
| `SkillFilled-Personality` | Links a filled skill's levels to the personality traits they take (`events/skill_filled/personality.rs`). One Bedrock call names each trait's `level`, `strength` and `reason` on the lowest level it applies to, and the job writes them as `REQUIRES_TRAIT`. A skill that isn't `ready`, or already has trait requirements, is left as it is. |
| `SkillFilled-Abilities` | Links a filled skill's levels to the abilities they take (`events/skill_filled/abilities.rs`). It finds the 5 occupations nearest the skill by meaning, and one Bedrock call reads the skill, its levels, each ability's anchors and those occupations with the levels O\*NET rates they take. It names the occupation whose work is doing the skill as `PERFORMED_IN`, if one is, and each ability's `level` (on O\*NET's anchored scale, over 7), `strength` and `reason` on the lowest level it applies to, and the job writes them as `REQUIRES_ABILITY` in place of any the skill had, and marks the skill's `abilityScale` `anchored`. A skill that isn't `ready`, or is already anchored, is left as it is, so replaying the archive to its rule recomputes only the skills written before the scale. |
| `ConditionAdded-Abilities` | Links a condition a person added from Mondo or HPO to the body functions and parts it affects (`events/condition_added/abilities.rs`). One Bedrock call reads the condition, its other names and its broader conditions with what they affect, and picks from every body function and the major body parts (organs, systems and regions); the job writes them as `AFFECTS`. A condition that already affects something is left as it is. |

| kind | what it does |
|---|---|
| `personality_scoring` | Scores one person from every answer in the scenarios they've finished, in one Bedrock call. It records the evidence for each trait on the answers it came from, then scores every trait from all of the person's evidence. It never writes the report. The api queues it when the person asks for their answers to be scored and has finished a scenario since they were last scored. Then it removes the `JobRunning` node the api put on them, which holds off contests and tells the ui scoring is done. |
| `personality_contest` | Reviews one piece of evidence the person contested, by explaining their answer or saying the evidence misread it. One Bedrock call reads every answer in that scene, with its evidence and what the person said before, and either changes or removes just that evidence, or rejects the contest. Either way it writes a reply for the person. When the evidence changes, it rescores every trait. A contest that can't be reviewed is rejected, so it never stays pending. |
| `personality_report` | Writes one person's report (`{"person_id": "..."}`) from their scores, if they've finished every scenario and are fully scored. The api queues it when the person asks for their report, and nothing else writes one. A report that can't be written keeps the old one, sets `personalityReportFailedAt` and gives back the credit spent on it, so the ui offers to try again. |
| `abilities_summary` | Writes Atlas's summary of everything one person has added to Abilities (`{"person_id": "...", "input": "..."}`). The api gathers `input`, everything they've added as JSON, and queues it when they ask for the summary on Your results. One Bedrock call writes it, and it's kept with `input`, which marks it stale once what it was written from changes. A summary that can't be written is marked failed and gives back the credit spent on it, so they can ask again. |
| `resume_import` | Reads a resume one person uploaded (`{"person_id": "...", "key": "..."}`, the PDF's key in the evidence bucket) for the skills and topics it shows, each at a level, and the noteworthy things they achieved, each with the skills and topics it shows. One Bedrock call reads the PDF, and each name goes through its resolver to find the skill or topic it already is, creating nothing. What it found is kept on the Person for them to change and confirm on Your Resume. A resume that can't be read is marked failed and gives back the credit spent on it. |
| `overall_summary` | Writes Atlas's overall summary of one person (`{"person_id": "...", "input": "..."}`), on the Overall view of their profile. The api gathers `input`, everything they've been mapped on, how their skills link to the rest, and their achievements, as JSON, and queues it when they ask for it. One Bedrock call writes it, and it's kept with `input`, which marks it stale once what it was written from changes. A summary that can't be written is marked failed and gives back the credit spent on it, so they can ask again. |

## Running locally

Off Lambda it's a server on `PORT` (3001), which `application/local` runs in docker. The api posts each job to `/jobs`
(`JOBS_URL`), and the bus posts each event to `/events` (`EVENT_BUS_URL`), which runs every handler in `HANDLERS`
(`src/events/mod.rs`) whose source and type match it, as the rules in `infrastructure/events.tf` do. At most 10 run at once.

## Deploying

On Lambda, each invocation is one job or event, and at most 10 run at once. `infrastructure/jobs_lambda.tf` creates the
function and the `atlas-jobs-failed` queue, which holds jobs and events that failed twice, and `infrastructure/events.tf`
creates the bus and the rules. To ship new code, run `./deploy.sh`, which builds in docker with `apis/` mounted so it can see `atlas-shared`.
