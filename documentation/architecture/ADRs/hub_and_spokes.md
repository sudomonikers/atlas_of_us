# ADR: A hub and spokes, a graph in three parts, and operational records in DynamoDB

**Status:** Accepted, 4 Dec 2026
**Where it lives:** `application/apis/atlas-shared/src/` (`auth`, `store`, `accounts`, `stripe`),
`application/apis/atlas-data-api/src/organizations/`, `application/apis/atlas-business-api/`,
`application/apis/atlas-soulmates-api/`, `application/ui/atlas-data-ui/`,
`application/infrastructure/dynamodb.tf` and `dynamodb_tables.json`, `application/infrastructure/data_api.tf`, and the
migrations `034_graph_parts.cypher`, `035_operational_records.py` and `036_operational_records_cleanup.cypher` in
`application/database/migrations/`

## Context
The Atlas started as one app, and grew three more around it: business.atlas-of-us.com (occupations, and organization
accounts for the data API), soulmates.atlas-of-us.com, and the data API at data.atlas-of-us.com. Each grew where it was
easiest to put it:

- **atlas-api served every site.** The business site's organization accounts, keys, billing and usage were routes in
  atlas-api, beside the main app's, and the data API read the same organizations from the graph.
- **The graph held everything.** Beside the model of what a person can be and each person's place on it, it held the
  questions and scenes the app measures people with, and records that say nothing about people: one-time phone codes,
  checkouts, job locks, the Bedrock budget switch, API keys, usage counters, settings for which intros someone has
  seen, feedback and email replies. A Person node also held its account: its Cognito `sub`, credits, subscription,
  admin flag and the state of each paid write.
- **Nothing in the graph said which of these a node was,** so the model couldn't be read, exported or reasoned about
  apart from the rest.

## Decision

### A hub and its spokes
**The hub** is what maps a person: the graph, atlas-api, atlas-jobs, atlas-shared and atlas-of-us.com.

- **atlas-api is the hub's API,** for every change a person makes to their own map, and for reading it.
- **atlas-jobs does the hub's slow work,** reacting to events and running on schedules, with full access to the
  graph. It also runs the scheduled work of the spokes, such as the data API's hourly usage report.
- **Accounts are the hub's.** Every site signs people in through atlas-api's `/api/auth`, which each site's CloudFront
  sends to atlas-api.
- **Occupations are the hub's,** with how close a person is to each, since a person's own agents read them too.

**A spoke** puts the map to work for one purpose, with a site and an API of its own:

| Spoke | Site | API |
|---|---|---|
| Data | data.atlas-of-us.com (`atlas-data-ui`) | `atlas-data-api`: `/v1` and `/mcp` for organization keys, `/api` for the site |
| Business | business.atlas-of-us.com (`atlas-business-ui`) | `atlas-business-api` at `/api/business` |
| Soulmates | soulmates.atlas-of-us.com (`atlas-soulmates-ui`) | `atlas-soulmates-api` at `/api/soulmates` |

**Every spoke has an API of its own,** at `/api/<spoke>` on its site, where the spoke's logic goes. Its site's other
calls go to atlas-api: signing in, and what the hub serves, such as the occupations the business site shows and the
profile the soulmates site reads.

**What a spoke may do:**

- **Read the graph directly,** with its own queries. A query two crates need lives in atlas-shared.
- **Write the records it owns,** in its own tables and labels.
- **Write the model only through atlas-shared,** with the same resolvers the hub runs, so a name means one node
  whoever asks. The data spoke resolves the organization a person asks an account for this way.
- **React to the hub's events** on the event bus.
- **Check the tokens people sign in with** using atlas-shared's `auth`, which verifies a Cognito access token and finds
  the person's account.

### The graph in three parts
Every node carries one of three labels beside its own:

| Label | What it is | Nodes |
|---|---|---|
| `Atlas` | The model of what any person can be, and the world they live in | Topic, Idea, BloomLevel, Skill, DreyfusLevel, Ability, BodyFunction, BodyPart, Condition, Characteristic, PersonalityDomain, PersonalityTrait, Occupation, WorkDemand, Organization |
| `Profile` | What is known about one person | Person, Evidence, Achievement |
| `Instrument` | How the Atlas measures people | PersonalityScenario, PersonalityScenarioQuestion, QuizQuestion, Collection, Measurement, MeasurementNorm, AbilityTip |

- **`MATCH (n:Atlas)` is the model alone,** and its relationships among themselves are the model's. A relationship
  that touches a Profile node is that person's.
- **Every write that makes a node gives it its part,** in the API, the jobs, atlas-shared and the seeds, and migration
  `034_graph_parts.cypher` gives every existing node its part.
- **A Person is a person, whoever made it.** People with accounts and the people others import into their networks are
  both Profile. What tells them apart is `username`, which only an account has.
- **Contact details are Profile.** A person's phone and email stay on their Person, and the emails, phones and
  LinkedIn address imported for someone without an account move from PersonConfig onto their Person.

### atlas-api's routes by part, its code by domain
atlas-api's routes follow the parts, with a fourth for running the Atlas:

| Routes | What they serve |
|---|---|
| `/api/atlas/...` | The model: skills, topics and ideas, abilities, anatomy and conditions, personality traits and domains, occupations |
| `/api/profile/...` | One person: their levels and evidence, abilities and readings, personality answers, scoring and report, the closest occupations, their people, resume, achievements, the overall summary, and the profiles people share |
| `/api/instrument/...` | Measuring people: topic questions, collections, and the measurements with their norms |
| `/api/auth`, `/api/operations/...` | Signing in and the session at `/api/auth`, which every site sends to atlas-api; settings, agent keys, credits, feedback and the admin pages |

- **The code is one folder per domain** (`skills/`, `topics/`, `abilities/`, `personality/`, `occupations/`, `social/`,
  `resume/`, `evidence/`, `achievements/`, `people/`, `operations/`), as the docs, jobs and sites are. Inside a domain,
  each part is its own file or folder (`atlas`, `profile`, and the instruments, such as `quiz.rs` and
  `measurements/`), and the helpers they share stay private to the domain.
- **`api/http.rs` puts each domain's routes together by part,** so the API's shape reads in one place. Beside it,
  `api/mcp.rs` is the other way in, for people's agents. Neither owns data.
- **The crate's top level is in tiers:** the domains; what's built on several of them (`people/`, `resume/`,
  `evidence/`); the ways in (`api/`); `operations/`; and plumbing (`helpers/`).
- **A handler lives with what it's mainly about.** A skill's page is Atlas, with the signed in person's level as an
  extra; recording a reading is Profile, calling the measurement's code.

### Operational records in DynamoDB
Records about running the Atlas live in DynamoDB tables, on demand, defined once in
`infrastructure/dynamodb_tables.json` for Terraform and for the local stack:

| Table | Owner | Key | What it holds |
|---|---|---|---|
| `atlas-accounts` | Hub | `personId` | The account: Cognito `sub` (indexed), admin, credits, subscription and Stripe customer, settings, the state of each paid write and running job, and the number of API keys |
| `atlas-phone-codes` | Hub | `phone` | The one-time code last texted to a phone, which expires on its own |
| `atlas-checkouts` | Hub | `id` | Each Stripe checkout a person starts, indexed by person while it's open |
| `atlas-api-keys` | Hub | `hash` | People's keys for their own agents, indexed by person |
| `atlas-flags` | Hub | `name` | Switches the whole Atlas reads, such as the Bedrock budget cutoff |
| `atlas-feedback` | Hub | `id` | What people tell us about the app |
| `atlas-email-replies` | Hub | `emailId`, `sentAt` | Replies an admin sent to an email |
| `atlas-organization-accounts` | Data | `organizationId` | An organization's account: its owner (indexed), status (indexed), Stripe billing and number of keys |
| `atlas-organization-keys` | Data | `hash` | Organization keys, indexed by organization |
| `atlas-usage` | Data | `organizationId`, `hour` | Calls each hour, indexed while unreported |

- **Spending a credit is one conditional update** of the account: it spends when there's a credit or a subscription,
  and marks the write asked for. Settling a checkout is one transaction over the checkout and the account, so it adds
  once.
- **Limits are counters on the owner's item.** Making a key adds to its account's count only below the limit, and
  revoking one takes it away.
- **Each Lambda's role reaches only the tables it uses.**
- **Admins are set by hand** on their account item.

### Organization accounts in the data spoke
- **atlas-data-api serves the data site's `/api`:** asking for an organization account, approving it, billing through
  Stripe Checkout, keys and usage. People call it signed in, through the data site's CloudFront.
- **data.atlas-of-us.com is the data site,** with `/v1` and `/mcp` for organization keys, `/api/auth` sent to atlas-api,
  and `/api` sent to the data API.
- **Admins approve organizations on the data site.**
- **The Stripe client lives in atlas-shared,** since atlas-api and the data API both use it.

## Alternatives considered
- **Spokes reading through atlas-api.** atlas-api's routes answer for one signed in person and change with the main
  app, a spoke's questions are about many people, and every read would cost two Lambdas. This was also turned down for
  the data API in `data_api.md`.
- **Instruments in a store of their own.** Questions test a topic at a level, scenarios are scored into traits, and the
  queries that pick the next question join the person, the topic and its questions. Kept in the graph, under a label
  of their own, they stay joined to what they measure.
- **One DynamoDB table for every record,** keyed by kind and id. Fewer resources, at the cost of keys that hide what a
  table holds. A table per kind of record reads plainly and gives each Lambda's role a plain list.
- **Accounts in the graph, with only the separate nodes moved.** The Person would stay part account record, and
  spending would keep its graph lock.
- **Organization pages on the business site, calling the data API.** One spoke's site would depend on another's API.
- **atlas-api's code in a folder per part.** A domain's code would sit in three or four folders, apart from the docs,
  jobs and sites that are by domain, and the parts would share helpers across folders.
- **Organization as Profile.** An Organization is shared by everyone who worked there, and statistics are read across
  it, so it's part of the world the model describes, as places, events and works will be. What's a person's is their
  `WORKED_AT`, which touches their Person.

## Consequences
**What it gives us**
- **The model can be read, exported and checked alone,** with `MATCH (n:Atlas)`.
- **Each spoke deploys and scales on its own,** and the hub's API changes with the main app alone.
- **The graph holds only people and what they can be,** and records with lifetimes of their own expire, count and lock
  the way DynamoDB does those natively.

**What it costs**
- **A second store,** with its own tables to create, back up and run locally. The local stack runs DynamoDB Local, and
  `atlas_data.py` exports production's tables beside its graph.
- **Every node made needs its part label.** A node without one is outside every part.
- **Reading an account and a profile together takes two reads,** such as a paid write's state and the writing itself.
- **A spoke's queries depend on the graph's shape,** which a change to the data model has to keep in step.

## Moving over
1. **The DynamoDB tables are created** (`dynamodb.tf`), with the roles' access to them, the data site's bucket and
   distribution (`data_api.tf`), and the business and soulmates APIs' Lambdas (`business_hosting.tf`,
   `soulmates_hosting.tf`).
2. **`034_graph_parts.cypher`** gives every node its part, copies the contact details imported for people without an
   account onto their Person, and removes the orphaned `Thought` nodes. The running code reads none of these, so it runs
   before the deploy.
3. **`035_operational_records.py`** copies the accounts and operational records from the graph into the tables.
4. **The new code is deployed:** atlas-api, atlas-jobs and the spokes' APIs, with atlas-business-api and
   atlas-soulmates-api new, then the sites, with atlas-data-ui new.
5. **`036_operational_records_cleanup.cypher`** removes the operational nodes, the account properties, `MEMBER_OF`
   and their constraints from the graph.
