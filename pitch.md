# The Atlas Of Us

**A map of everything a person can be: who you really are, and what it takes to become who you want to be.**

## The problem
Knowing yourself comes in pieces. A personality test gives you a type, a knowledge test a score, a fitness tracker your
heart rate, a DNA report your ancestry, and a career quiz a list of jobs. None of them talk to each other, and none of
them is you. There's nowhere to see everything you are in one place.

The same is true for companies. Every product that depends on knowing people (dating apps, job boards, recruiters, learning platforms) builds its own
shallow, self-written profile of each user. Those profiles are unreliable, because people describe who they'd like to
be rather than who they are, and they're stuck in silos, so every new app starts from zero. Dating shows it most
clearly: apps built on photos and swiping optimize for engagement, not fit, and their users are worn out.

## The Atlas: a graph of who you are
The Atlas Of Us is one connected model of a person, set inside a model of everything a person can be:

- **Personality:** the Big Five and its 30 facets (IPIP-NEO)
- **Abilities:** 46 cognitive, physical, psychomotor and sensory abilities (O\*NET), backed by 50-plus measurements
  compared against population norms
- **Body:** the WHO's 346 body functions, 3,400-plus parts of anatomy with a 3D model, and health conditions
- **Knowledge, beliefs and values:** a graph of topics broken down into single ideas, each topic known to one of Bloom's
  six levels, from Remember to Create, along with what someone understands, believes, endorses and holds dear
- **Skills:** each skill on the Dreyfus model's five levels, from Novice to Expert, with every level linked to the
  knowledge, abilities and traits it takes
- **Work:** 894 occupations from the U.S. Department of Labor, each mapped to what it takes across all of the above

Because it's one graph, the parts explain each other. A skill links to the traits it takes, a job to the skills, and
a condition to the body functions it affects.

## Why it's trustworthy: measured, not claimed
The Atlas works out who you are from what you do, not from adjectives you pick:
- Personality is scored from choices in interactive story scenes, and you can challenge any conclusion.
- Abilities come from 27 tests built for the Atlas, plus published self-tests, run in the app or at home, such as
  reaction time, reasoning, dexterity and vision.
- Knowledge is placed by quizzes; skills are backed by evidence and achievements, including ones imported from a resume.

## Built on decades of science
The Atlas doesn't invent its own scales. Every part of it rests on a well-known framework, so a profile means
something outside the app:

| Part | Framework | Background |
|---|---|---|
| Personality | The Big Five, measured with the IPIP-NEO's 30 facets | The most widely studied model of personality, backed by decades of research across cultures |
| Knowledge | Bloom's taxonomy (revised) | The standard for levels of learning in education since 1956, revised in 2001 |
| Skills | The Dreyfus model of skill acquisition | Used to describe the road from novice to expert since 1980, widely used in nursing, medicine and engineering |
| Abilities and work | O\*NET | The U.S. Department of Labor's database of work, built from job analysts and workers |
| Body | The WHO's ICF and the Foundational Model of Anatomy | The World Health Organization's classification of how bodies function, and the reference model of human anatomy |
| Measurements | Published population norms | National health surveys and published studies, so a reading becomes a percentile |

## Spot your gaps, and fill them
Courses, career quizzes, coaches and fitness apps all guess where you're starting from. The Atlas knows. It has who you
are now, and what any goal takes, down to the level: a job takes these skills, each skill level takes this knowledge,
these abilities and these traits, and each idea has the ideas you need to understand first. So it can show you exactly
what stands between you and where you want to be, and how to close it:
- **The real gaps, not the generic ones:** only what you're missing, skipping what you already have.
- **What's easy for you and what's hard:** a skill you can learn, a trait that goes against your grain, or an ability
  that barely changes with practice and is better worked around.
- **The order to learn in:** a path that follows what each idea and skill needs first, starting from where you are.
- **Goals you hadn't considered:** the work and skills you're already closest to.

## Why people spend hours in it
Soulmates gives people a reason to finish their Atlas, but the Atlas is worth the time on its own. People already go
looking for this: personality tests like 16Personalities, DNA reports like 23andMe and career quizzes are some of the
most popular things on the internet, and each gives you one thin slice: just your personality, just your knowledge,
just your genes. Everything else gives you one piece; nobody puts it all together. The Atlas is the full summary of a
person: everything you are, connected, in one place.

- **See how you stack up:** every test, measurement and trait shows where you sit among everyone else, as a
  percentile against national norms and other Atlas users. Your reaction time, your reasoning, your grip strength,
  your conscientiousness. People can't resist knowing where they rank.
- **Read about yourself:** Atlas writes plain-language summaries of your personality, your abilities and your whole
  profile, with your strengths and what to watch for.
- **Look up any job or skill and see exactly what it takes:** pick something like "nurse," "chef" or "pilot" and see,
  level by level, the skills, knowledge, abilities and personality it takes, what you already have, and what's left.
  Almost nobody can get that answer today.
- **Get a plan:** your gaps, which ones are easy for you and which are hard, and the order to close them in.
- **It's fun to fill out:** personality comes from playing through story scenes, and abilities from short tests and
  games, so building the profile is part of the payoff, not a form to get through.

Every hour someone spends on this makes their profile deeper, which makes their match better, their job matches
better and the graph more valuable.

## What it makes possible
The profile is the product people come for: who they are now, who they could become, and how to get there. Each app
built on top of it is another way to make money from the same data.

1. **Soulmates (first):** you don't browse. You fill out your Atlas and get one match, chosen from personality, values,
   beliefs, interests and lifestyle, with the reasons you fit. It also gives people a reason to finish their profile.
2. **Atlas for Business (next):** set people against what roles take to match candidates to jobs and jobs to
   candidates, find a team's gaps, and see who on staff could grow into an open role. Its first piece is already built,
   showing how far someone is from each of 894 occupations.
3. **And more:** friends and cofounders, learning paths, coaching, products matched to real needs and goals. Anything
   that's better when it actually knows the person.

## Business model
- **Core app:** free to build your profile; credits and subscriptions for Atlas's written summaries (built, on Stripe).
- **Soulmates:** paid matching for consumers.
- **Business:** subscriptions or per-hire fees for companies.

## Where it is today
Built solo and running on AWS (Bedrock for the AI, Lambda, CloudFront), with a Neo4j graph:
- **Built:** personality scenes and scoring, abilities and in-app tests, the skills and topics graphs, occupations,
  resume import, and credits and payments.
- **In progress:** Soulmates. The app is built, and the matching engine is next.

## Competitors
Plenty of products cover a piece of a person. None puts the pieces together, and none uses one profile across dating,
work and growth.

| Who | What they do | What they cover | What they don't |
|---|---|---|---|
| Known | AI voice interview, then one dating match to meet within 24 hours (raised close to $10M) | Personality and preferences, from a short conversation | Abilities, knowledge, skills, body; anything beyond dating |
| Tinder Chemistry | Tinder's test of matching from quick questions and, with permission, camera roll photos | Personality and interests | Anything measured; it's a feature, not a profile |
| Lamp, Fate, SciMatch, Nocaps | No-swipe dating that matches on personality or values | Personality and values, from a questionnaire or chat | Depth, and anything beyond dating |
| 16Personalities, KnowU, SoulSync | Personality tests and self-discovery profiles | Personality, some emotional intelligence and IQ | Skills, knowledge, body, and what to do with the result |
| CareerExplorer, Truity, O\*NET's profilers | Career quizzes that suggest jobs | Interests, aptitude, personality | A level-by-level plan to close the gaps |
| Cognisess and other hiring assessments | Game-based tests for employers screening candidates | Skills, personality, thinking, values | A profile the person keeps and uses everywhere |
| "AI twin" apps (Twineo, TwinMe, Mind Bank Ai) | A copy of you: your opinions, your wearable data, or a chatbot that talks like you | One slice each | Measurement; they imitate you rather than map you |

The approach has academic backing. A 2025 study in the *Journal of Applied Psychology* (Liu, Hoff, Chu, Oswald and
Rounds) found that "most existing fit measures are limited in that they focus on single individual difference
domains." Across three studies of about 2,000 people, combining interests, values, knowledge, skills and personality
better predicted the work people chose, how satisfied they were and what they earned. The study relied on people rating
themselves, and left out abilities as too abstract to self-report. The Atlas measures both directly, with tests,
quizzes and percentiles against population norms.

## Why now
Large language models make it possible to read open-ended answers, build out a knowledge graph and explain a match in
plain language at a cost that wasn't possible a few years ago. Meanwhile, people are openly tired of swipe-based dating
and keyword hiring.

## What I'm looking for
Feedback, introductions, early Soulmates users, and conversations with anyone interested in what a deep, measured model
of people makes possible.
