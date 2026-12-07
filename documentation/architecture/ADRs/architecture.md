# Atlas Of Us Architecture

If you have not yet, please start by reading summary.md

If you have already done so, let's dive in! The Atlas Of Us has a lot of moving pieces and parts, and there are distinct files explaining each of those, this file explains the general architecture.

## General Architecture
The Atlas Of Us is an extremely data-centric application with a TON of complexity found in our graph database. See data_model.md for more information. The application is a hub and its spokes, all deployed on the AWS cloud: the hub maps who a person is, and each spoke puts that map to work for one purpose. The decision is in `hub_and_spokes.md`.

The hub is technically partitioned mostly because of the nature of our data. While our different traits (sub-graphs) are somewhat distinct and have their own business rules, they are also extremely intermingled. This is a graph database after all and the whole point is that there are connections going this way and that. Modeling a human being (or all of them) is by nature an extremely intermingled thing. You cannot describe one thing without bringing in everything else. Your skills for example are highly reliant on your knowledge and some are reliant on physical characteristics, though others might be reliant on your personality attributes. It is pretty much the same across all of the traits.

So the hub contains the chaos in one place: one graph, one API that changes it, and one worker that does its slow work. The spokes sit outside it, each with its own purpose, reading the graph and keeping records of their own.

## The Hub
The hub is what maps a person:

- **atlas-of-us.com** (`application/ui/atlas-of-us-ui`), where people build out their profile and level themselves up.
- **atlas-api**, the API for every change a person makes to their own map and for reading it, and where everyone signs in. Its routes follow the parts of the graph: `/api/atlas` for the model, `/api/profile` for one person, `/api/instrument` for how people are measured, and `/api/operations` for running the Atlas, with signing in at `/api/auth`. It also serves people's own agents over MCP.
- **atlas-jobs**, the worker for slow work: the jobs atlas-api hands it, the jobs that react to events on the event bus, and work on a schedule. It has full access to the graph.
- **atlas-shared**, the code more than one of the APIs and atlas-jobs run: the resolvers that keep each skill, topic, occupation and organization existing once, publishing events, the operational records, checking who's signed in, and Stripe.

## The Spokes
Each spoke has a site and an API of its own, at `/api/<spoke>` on its site. A spoke reads the graph directly, writes the records it owns, writes the model only through atlas-shared's resolvers, and reacts to the hub's events.

| Spoke | Site | API |
|---|---|---|
| Data | data.atlas-of-us.com (`application/ui/atlas-data-ui`), where organizations manage their accounts on the data API | `atlas-data-api`, serving reference data and population statistics to organizations, and the data site |
| Business | business.atlas-of-us.com (`application/ui/atlas-business-ui`), which puts the map to work, starting with occupations (see `../occupations.md`) | `atlas-business-api`, with the occupations it shows from atlas-api |
| Soulmates | soulmates.atlas-of-us.com (`application/ui/atlas-soulmates-ui`), which matches each person with the one person who fits them | `atlas-soulmates-api`, with the profile it reads from atlas-api |

## How It Runs

### The sites
Each site is a React app in its own S3 bucket behind its own CloudFront distribution, all sharing one WAF and one certificate. The sites are strictly a presentation layer with all business logic handled in the APIs. Each distribution sends `/api/auth` to atlas-api, so every site signs people in with the same accounts, and sends its other API paths to the API that serves it.

### The APIs
atlas-api and each spoke's API run as a Lambda behind its function URL, which only CloudFront can call, signing each request. Accounts live in an Amazon Cognito user pool: atlas-api signs people in, and every API checks the access tokens it issues.

### The worker and events
atlas-jobs runs as a Lambda. atlas-api invokes it with a job, an EventBridge rule invokes it with each event a module reacts to (see `../events.md`), and EventBridge schedules invoke it for work on a timer. Failed invocations are parked in a queue.

### Observability
Logs, metrics, traces, alarms and a dashboard for each app are in CloudWatch and X-Ray. One trace follows a request
through the jobs and events it sets off, with each graph query and AWS call inside it, and alarms email and text when
something fails. The decision is in `observability.md`.

### The data
Data is king in this application, and it lives in two stores:

- **The graph.** All a person can be, what is known about each person, and how the Atlas measures them, in one Neo4j graph database on Neo4j Aura. Every node is labeled with its part: `Atlas`, `Profile` or `Instrument`. See data_model.md.
- **The operational records.** What running the Atlas keeps beside the graph, such as accounts, keys, one-time codes and usage counts, in DynamoDB tables, each owned by the hub or a spoke.

Files people give, such as resumes and evidence, are kept in S3.
