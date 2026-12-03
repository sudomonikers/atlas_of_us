# ADR: Agent and company access through MCP, API keys and consented data offers

**Status:** Accepted for products 1 and 2, 3 Dec 2026. Product 3 is proposed.
**Where it lives:** `application/apis/atlas-api/src/mcp/` (the MCP server), `application/apis/atlas-api/src/auth/`
(keys), the `/mcp` behavior in `application/infrastructure/website_hosting.tf`, and the Credits page in
`application/ui/atlas-of-us-ui/src/credits/`. How it works is in `../mcp.md`. Product 2 is the data API, decided in
`data_api.md` and described in `../data_api.md`.

## Context
Two groups want to reach Atlas data from outside the UI:

- **People with their own agents.** They want to connect Claude, ChatGPT, Cursor or their own code to their Atlas profile and
  build things the UI doesn't show.
- **Agents and companies.** They want to query Atlas data for their own needs: occupation and skill models, and the people
  whose profiles fit what they're looking for.

The most valuable data is the individual profile: personality, abilities, skills, evidence and occupational fit. That data
belongs to the person, so its use by anyone else needs their consent, and people could be paid each time it's used.

The api already has what payment needs: Stripe Checkout, a credits balance and subscription on the Person, and `spend` and
`refund`, which take a lock and return a 402 when someone is out of credits (see `../credits.md`).

Sharing personal data with companies has legal consequences that shape the design:

- **Selling personal data.** State privacy laws (CCPA and its counterparts) treat handing personal data to a company for money
  as a sale. A sale needs opt-in consent and may require registering as a data broker in several states.
- **Hiring and other eligibility decisions.** Atlas data is about occupational fit. A company using it to decide on hiring,
  credit, insurance or housing could make the Atlas a consumer reporting agency under the FCRA, with duties for accuracy,
  disputes and checking why each buyer wants the data.
- **Psychometric data.** Some of these laws may treat personality results as sensitive data.

## Decision
Outside access comes in three products, built in this order. They share one way to authenticate, one meter and one MCP server.

### 1. Personal agents
A person connects their own agents to their own data, and the agents read it.

- **An MCP server in the api,** built with the official Rust SDK (`rmcp`) and mounted at `/mcp`. It uses the Streamable
  HTTP transport, stateless, with plain JSON responses, which fits the Lambda function URL. Each tool calls the handler
  behind a read route of the app, so agents read exactly what the app shows.
- **Read-only.** The tools cover the caller's own profile and results, and the reference data on skills, topics and
  occupations. Every change a person makes, and every summary or report that spends a credit, happens in the app.
- **API keys.** A person creates and revokes keys on the Credits page. An `ApiKey` node linked to the Person holds a hash
  of the key, its name, when it was created and when it was last used. The full key is shown only once, when it's
  created. A key lasts until it's revoked.
- **Two credentials on `/mcp`.** A caller presents an API key (`atlas_sk_...`) or a Cognito access token. Both resolve to
  the same `person_id`, and each call records which one it was. API keys open `/mcp` alone; the app's routes take
  Cognito tokens.
- **Requests reach the api through CloudFront.** CloudFront signs its requests to the api's function URL in
  `Authorization`, and the signature covers the body by its SHA-256 in `x-amz-content-sha256`. The web app sends that
  hash itself; MCP clients send a plain bearer token. A Lambda@Edge function on the `/mcp` behavior's origin request
  adds the hash and moves the caller's bearer token into `x-atlas-token`, the header the app's token travels in. The
  WAF rate-limits `/mcp`.
- **Agents connect with a key first:** Claude Code, Cursor and the SDKs take a bearer header. The Claude.ai and ChatGPT
  connectors come next, through OAuth with a client registered for each in the Cognito pool and Cognito's managed
  login. Both connectors accept a pre-registered client.
- **Payment.** Agent access comes with the Unlimited subscription. Making a key takes one, and every call to `/mcp`
  checks it, so a lapsed subscription stops a person's agents and a renewed one starts them again. Each call is logged
  with the person, the credential and the tool, which shows how agents use the Atlas.

### 2. Companies querying reference and aggregate data
A service of its own at data.atlas-of-us.com, decided in `data_api.md`.

- **Organizations are the accounts,** approved by an admin, each with its own keys.
- **Versioned routes under `/v1`, and MCP,** billed per call on a metered Stripe price with a free monthly allowance,
  with a rate limit on each key.
- **Data:** the occupation, skill, topic and ability models, organizations, and population statistics. A group under
  20 people is held back and counts are rounded to the nearest 5, so no individual can be picked out. People are paid
  for their data in product 3 alone.

### 3. Consented data offers
Companies send their questions into the Atlas, and individual data stays there until each person agrees to share it.

1. **A company makes an offer:** who it's looking for (skills, fit to a role, a profile), its purpose, which fields it wants,
   and what it pays each person.
2. **Matching runs inside the Atlas.** The company sees how many people match, as long as the count meets the minimum group
   size.
3. **Each matched person who has turned on offers gets the offer in the Atlas:** "Company X wants to [purpose]. Share
   [these fields] for $Y?" They accept or decline each one.
4. **When someone accepts,** the fields they agreed to are released to that one company for that one purpose, and the person
   is paid through Stripe Connect. The Atlas takes a share.
5. **Every release is recorded:** who received which fields, when, and for what purpose. A person can see their own history.

Receiving offers is opt-in, and each offer carries its own consent. Product 3 launches after a legal review covering the
FCRA, state privacy and data broker laws, and the terms for buyers.

## Alternatives considered
- **A blanket opt-in that lets companies pull matching profiles.** Simpler, but each person consents once for every buyer
  and purpose, and data breached at any buyer exposes everything shared. Offers give consent for each use and pay for each
  use, and a buyer holds only what was agreed.
- **x402 (HTTP 402 paid with a stablecoin header).** Lets agents pay per call with no account. Buyers of products 1 and 2
  have accounts and credits, so x402 is a possible second payment method on `/v1` once anonymous machine buyers appear.
- **Amazon Bedrock AgentCore Gateway in front of the tools,** with a `CUSTOM_JWT` authorizer on the Cognito pool and
  Cedar policies per tool. It adds a second service, a tools Lambda or an OpenAPI target to reach the api, and an
  interceptor Lambda for API keys. The api's own check covers one kind of caller and read-only tools. The gateway is
  worth another look when company callers and per-tool policy arrive with product 2.
- **Claude.ai and ChatGPT connectors from the start.** Both need an OAuth authorization server, and Cognito offers
  pre-registered clients with its managed login, on a sign in page of its own beside the api's. Keys serve the agents
  people use today, and the connectors follow.
- **A separate MCP service.** The tools wrap existing handlers, so mounting them in the api reuses its auth, state and
  deployment.

## Consequences
**What it gives us**
- **One set of keys, metering and MCP tools** serves people, their agents and companies.
- **People control and profit from their data.** Each use is consented to and paid, which also gives them a reason to keep
  their profiles current.
- **Companies get people who chose to respond,** which is worth more than raw records.
- **Products 1 and 2 have no personal data leaving the Atlas** beyond a person's own, so they can ship before the legal review.

**What it costs**
- **Keys are a new way into the account.** They need hashing, revoking, rate limits and a record of last use.
- **`/v1` is a public contract.** Changing it means a new version.
- **Product 3 brings legal and operational work:** company accounts and checks on buyers, Stripe Connect onboarding and tax
  forms for payouts, the audit log, and possibly FCRA compliance and data broker registration.
- **OAuth** through Cognito's managed login is needed before the Claude.ai and ChatGPT connectors can be used.

## Open questions
- What a call costs for each product, and whether API calls draw from the existing credits or a balance of their own.
- The minimum group size for match counts in product 3.
- Whether offers used for hiring are allowed at all, or excluded in the terms to keep the Atlas outside the FCRA.
