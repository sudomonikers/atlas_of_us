# ADR: Observability on CloudWatch and X-Ray, with spans in the code

**Status:** Accepted, 6 Dec 2026
**Where it lives:** `application/apis/atlas-shared/src/telemetry.rs` (logs, spans and metrics for every crate),
`application/apis/atlas-shared/src/graph.rs` (the graph, with a span for each query), and
`application/infrastructure/observability.tf` (tracing, alarms and dashboards)

## Context
The Atlas is a hub and its spokes (`hub_and_spokes.md`), all serverless: five Rust Lambdas behind CloudFront, an event
bus, a queue for failed jobs, DynamoDB, Cognito, Bedrock and SES on AWS, with the graph on Neo4j Aura and billing on
Stripe. Much of its work is asynchronous: atlas-api hands jobs to atlas-jobs, the bus hands events to its handlers, and
a schedule runs the usage report. Whether a fill or an import finished, and where a slow request spent its time, takes
following work across those hops.

Every crate logs JSON lines through `tracing` to CloudWatch Logs. Lambda, SQS, DynamoDB, EventBridge and CloudFront
publish their own metrics to CloudWatch, and the Bedrock budget emails as spend nears its limit and cuts Bedrock off past
it (`infrastructure/budget.tf`).

## Decision
**CloudWatch and X-Ray are the backend,** for logs, metrics, alarms, dashboards and traces, in the AWS account the
Atlas runs in.

**Traces follow work across every hop.**

- **Every Lambda traces actively.** Lambda starts a trace for each invocation, or continues the one it was invoked
  with, and the trace id reaches the code in `_X_AMZN_TRACE_ID`.
- **The trace travels with the work.** The AWS SDK sends the trace id on every call, so invoking atlas-jobs continues
  the request's trace, and each event published to the bus carries it to the handlers its rules invoke. One trace runs
  from a request through the jobs and handlers it set off.
- **Spans are `tracing` spans.** A request, a job and an event handler each have one, the AWS SDK opens one for each
  call (DynamoDB, Bedrock, EventBridge, S3, Lambda), and atlas-shared's `Graph` opens one for each query.
- **atlas-shared's telemetry layer sends the spans to X-Ray** as subsegments of the invocation, through the X-Ray
  daemon Lambda runs beside the function. AWS calls are named by service and Neo4j queries as `Neo4j`, so both appear
  as their own nodes on X-Ray's service map. A request's span carries its route and status as annotations, so traces
  can be searched by either.
- **The spans stay vendor neutral.** `tracing-opentelemetry` sends the same spans to any OpenTelemetry backend, with
  no change to the code that opens them.

**Metrics come from the log lines.**

- **Custom metrics are log lines in CloudWatch's Embedded Metric Format,** written by atlas-shared's telemetry, in the
  `AtlasOfUs` namespace. CloudWatch turns each into a metric as it takes in the logs.

| Metric | Dimensions | What it counts |
|---|---|---|
| `Events` | `Event` | Each event published to the bus, such as `SkillFilled` or `TopicFillFailed` |
| `BedrockInputTokens`, `BedrockOutputTokens` | `Model` | The tokens each call to a model on Bedrock used |
| `JobDuration` | `Job` | How long each job and event handler in atlas-jobs ran, and through its sample count, how many ran |
| `ServerErrors` | `Service` | Each response with a 5xx status, by the API that answered |

- **AWS's own metrics cover the rest:** each Lambda's invocations, errors, duration and throttles, the failed jobs
  queue, DynamoDB's throttling, the bus rules' failed invocations, and each site's CloudFront requests and error rates.

**Alarms email when something needs a person.**

- **Alarms watch for what goes wrong:** a Lambda failing or throttled, an API answering with server errors, a job or
  event parked in the failed queue, a bus rule that can't invoke atlas-jobs, and DynamoDB throttling.
- **Each alarm publishes to the `atlas-alarms` topic,** which emails the address the Bedrock budget emails and
  texts the same person's phone.

**A dashboard for each app,** matching the Apps tab of the architecture diagram: the hub (atlas-api, atlas-jobs, the
bus, the failed queue, Bedrock and DynamoDB), and the data, business and soulmates spokes (each one's API and CloudFront
distribution).

**Product analytics starts from the events on the bus.** Each event is counted in `Events`, and the bus's archive keeps
every one, so what people do in the Atlas is read from the events the hub and its spokes already publish, inside the
Atlas's own AWS account.

## Alternatives considered
- **Prometheus and Grafana, self hosted.** Prometheus scrapes long running servers, and a Lambda has none to scrape:
  its metrics would go through a Pushgateway or a collector that remote writes, and Prometheus, Grafana and a trace
  store such as Tempo would be servers to run, patch and pay for around the clock, beside logs that are in CloudWatch
  already. Carrying a trace through Lambda invokes and the bus would be wired by hand.
- **Grafana Cloud as the backend.** Hosted, with a free tier, and the spans' vendor neutrality keeps it open. Logs and
  AWS's metrics would still start in CloudWatch, and a second place to look buys little at the Atlas's size.
- **The OpenTelemetry collector as a Lambda layer, exporting OTLP to X-Ray.** It runs beside each function and adds to
  every cold start, which for a Rust binary is most of the start. Writing subsegments to the X-Ray daemon Lambda already
  runs keeps the start as it is.
- **Metrics through the CloudWatch `PutMetricData` API.** Each would be a call made while answering, and it costs per
  call. A log line costs nothing to write and is already being sent.
- **A third party analytics script on the sites.** Personality results may be sensitive data
  (`agent_and_company_access.md`), and a script on profile pages would send what people do to another company.

## Consequences
**What it gives us**
- **A request, the jobs it started and the handlers those set off read as one trace,** with each graph query and AWS
  call timed inside it.
- **Failures reach a person by email and text,** rather than waiting to be noticed.
- **Every app has one page to look at,** in the account it runs in, with no servers to run.

**What it costs**
- **CloudWatch and X-Ray are billed by use:** log lines taken in, custom metrics by the hour they're sent, traces past
  X-Ray's free tier, and each alarm and dashboard. At the Atlas's traffic this is a few dollars a month.
- **The alarm emails need confirming** once, from the email the topic sends when it's made.
- **Texts to a US number need an origination identity of the account's own,** such as a registered toll-free
  number, with the account out of the SMS sandbox. The one-time codes' Notify senders carry codes alone.
- **Every graph call goes through atlas-shared's `Graph`,** which opens the span. A query made through `neo4rs`
  directly is untimed.
- **Traces start at the Lambda.** CloudFront and the time in the browser are outside them; CloudFront's own metrics and
  logs cover the edge.
