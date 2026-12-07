# How Agents Reach the Atlas

A person connects their own agents, such as Claude Code, Cursor or a script built on an MCP SDK, to their own Atlas.
The agent talks to the Atlas's MCP server and reads what the person can see in the app: their profile and results, and
the reference data on skills, topics and occupations. Agents read; everything a person changes, they change in the app.
Agent access comes with the Unlimited subscription.
The decision and the products that follow are in `ADRs/agent_and_company_access.md`.

## The pieces

| Piece | Where | What it is |
|---|---|---|
| The MCP server | `application/apis/atlas-api/src/api/mcp.rs` | A module of the api that serves the MCP tools at `/mcp` |
| API keys | `application/apis/atlas-api/src/operations/keys.rs` | Keys a person makes for their agents, and the check that turns a key into the person |
| The CDN | `application/infrastructure/website_hosting.tf` | Sends `/mcp` to the api with the caller's credential kept |
| The edge function | `application/infrastructure/website_hosting.tf` | Lambda@Edge on `/mcp` that readies each request for CloudFront to sign |
| The firewall | `application/infrastructure/waf.tf` | Rate limits on `/mcp` |
| The keys page | `application/ui/atlas-of-us-ui/src/credits/` | Where a person makes, names and revokes their keys, and copies the setup for their agent |

## How a call moves

```
agent ──HTTPS, Authorization: Bearer──▶  WAF + CloudFront  ──SigV4, credential in x-atlas-token──▶  atlas-api /mcp
                                         (edge function hashes                                       checks the credential,
                                          the body, moves the bearer)                                runs the tool's read
```

1. **The agent sends its credential as a bearer token,** the way MCP clients do.
2. **The edge function on CloudFront's `/mcp` behavior readies the request to be signed.** CloudFront signs its
   requests to the api in `Authorization`, and the signature covers the body by its SHA-256. The function moves the
   bearer into `x-atlas-token` and adds the body's hash, which the web app sends itself. The WAF's rate limits apply on
   the way in.
3. **The api finds who's calling.** An API key resolves to the Person who made it; a Cognito access token resolves the
   way it does for the UIs. Each call records which of the two it was.
4. **The api checks they're subscribed,** the same way credits do, so a subscription that renewed counts and one that
   lapsed stops their agents.
5. **The tool runs the same read as the matching route** and answers with the same data the app shows.

## Who can call
- **On `/mcp`, a caller presents an API key or a Cognito access token.** Keys suit agents and scripts. Cognito tokens
  are what the OAuth connectors for Claude.ai and ChatGPT will present once they're added.
- **The routes the UIs use take Cognito access tokens.** API keys open `/mcp` alone.
- **Every tool reads the caller's own data,** plus the reference data anyone signed in can read.
- **The caller is subscribed.** Every call checks, whichever credential it comes with.

## API keys
- **A subscribed person makes a key on the Credits page and names it** for the agent that uses it. The full key is
  shown once, when it's made. The Atlas keeps a hash of it.
- **Keys start with `atlas_sk_`,** so they're easy to spot in a config file or a leak scanner.
- **A key lasts until its person revokes it,** and works while they're subscribed. The keys page shows when each was made
  and last used, and lists their keys to revoke whether or not they're subscribed.

## Tools
Each tool reads what a page of the app reads, and is marked read-only so agents can call it without asking.

| Area | What agents read |
|---|---|
| Account | Who they are and their settings |
| Personality | Their trait scores, how far through the scenarios they are, and their personality report |
| Abilities | Their abilities and their abilities summary |
| Characteristics | Their characteristics, such as their sex and which hand they use |
| Skills | What they've achieved, their goals, practice, timeline, suggestions and next steps |
| Topics | Their engagement with topics |
| Overall | Their overall summary |
| Social | Their network of people, organizations and jobs |
| Occupations | Their closest occupations |
| Reference | Searching and reading skills, topics and occupations |

Written summaries and reports are read as they stand. Asking for a new one, which spends a credit, happens in the app.

## Metering
Agent access is part of the subscription, with no charge per call. Each tool call is logged with the person, how they
called (key or token), the key, and the tool, so the logs show how agents use the Atlas.
