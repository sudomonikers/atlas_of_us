# ADR: The data API, a service of its own for organizations

**Status:** Accepted, 3 Dec 2026
**Where it lives:** `application/apis/atlas-data-api/` (the service), `application/apis/atlas-api/src/organizations/`
(organization accounts, keys and billing), `application/apis/atlas-jobs/src/jobs/usage_report.rs` (the hourly usage
report), `application/infrastructure/data_api.tf`, and the organization pages of the business site. How it works is in
`../data_api.md`, and how calls are counted and billed in `../metering.md`.

## Context
Product 2 in `agent_and_company_access.md` lets companies query the Atlas's reference data and population statistics,
paying per call. Its callers are organizations rather than people, its routes are a public contract that changes only
by version, and it serves only counts over groups, with no individual's data. The Atlas already has Organization nodes,
made when people record where they've worked, by hand or from a LinkedIn import.

## Decision
**A service of its own, `atlas-data-api`, at data.atlas-of-us.com.**

- **Its own Lambda and CloudFront distribution,** behind the Atlas's WAF. It serves a versioned REST API under `/v1` and
  MCP at `/mcp`, with the same keys and the same data on both.
- **Its own queries and response types.** `/v1` changes only with a new version, so it shares no handlers with the app's
  api, whose routes change with the UI. It depends on `atlas-shared` for what's already there: embedding search text,
  and the key an organization's name resolves to.
- **The same edge function as the api's `/mcp`:** it moves the caller's bearer into `x-atlas-token` and adds the body's
  hash, so CloudFront's origin access control can sign the request.
- **Rate limits per key in the WAF,** counted by the `Authorization` header.

**Organizations are the accounts.**

- **A person asks for an account for their organization** on the business site. The name resolves to the Organization
  with the same key, or a new one, and the request waits for an admin.
- **An admin approves or declines each request by hand.** Approved, the organization is verified and the person who
  asked owns it.
- **Members are linked by `MEMBER_OF`,** separate from `WORKED_AT`, which anyone records about anyone.
- **The owner makes and revokes keys** (`atlas_co_...`), each kept as a hash on an OrganizationKey.

**Billing is metered in Stripe, reported hourly.**

- **A metered price** under the lookup key `api_calls`, with graduated tiers whose first is free each month. The free
  allowance and the price per call are set in Stripe.
- **Each call adds one to its key's Usage for the hour,** in the graph.
- **An hourly job in atlas-jobs reports each finished hour to Stripe** as one meter event per organization, with an
  identifier made from the organization and the hour, so a retry counts once.
- **A call is answered only for a verified organization with billing set up.** The hourly job also reads each billed
  organization's subscription from Stripe, and ends billing for one that's canceled or unpaid, so a canceled
  organization's keys stop within the hour.

**Statistics are counts over groups.**

- **Everyone with an account counts.** Stub people others import into their networks, and the testing personas, don't.
- **A group under 20 people is held back,** and every count is rounded to the nearest 5.
- **A fixed menu of statistics,** each with at most one filter: the levels people have reached in a skill or topic, the
  spread of a personality trait or an ability, the skills held alongside a skill, the skills of the people who've worked
  at an organization, and how many people the Atlas has.

## Alternatives considered
- **Routes in atlas-api, or the data API invoking atlas-api for its data.** atlas-api's handlers answer for one signed in
  person, its routes change with the UI, and invoking it means building HTTP events and two cold starts for each call.
- **Sharing the reference queries in `atlas-shared`.** One copy of each query, at the cost of tying the public contract
  to the app's own reads. The data API's queries are a handful of searches and lookups.
- **A `Company` label for accounts.** Organizations already exist for where people work, and the skills of people who've
  worked at one are a statistic in themselves.
- **Verifying an organization by its domain,** with a code sent to an address there or a DNS record. Admin approval
  serves the few organizations expected at first, and a domain check can come later.
- **A meter event for every call.** No job to run, but every call waits on Stripe, and usage is lost when Stripe is slow
  or down.
- **A setting for people to leave the statistics.** Counts this coarse identify no one, so everyone with an account is
  counted.

## Consequences
**What it gives us**
- **A public contract kept apart from the app,** deployed and scaled on its own.
- **Organizations from imports become customers** with nothing to migrate.
- **Calls never wait on Stripe,** and Stripe sees at most one event per organization per hour.

**What it costs**
- **A second set of reference queries** to keep in step with the data model.
- **Admin time** for each organization that asks.
- **Usage reaches Stripe up to an hour late,** so the business site's usage comes from the graph's counts.
- **Statistics about an organization's own past and present staff** are open to any verified organization. The minimum
  group size holds back small ones.
