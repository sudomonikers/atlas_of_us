# How Organizations Query the Atlas

Organizations query the Atlas's reference data and population statistics at data.atlas-of-us.com, over a versioned REST
API and over MCP, and pay per call. Every statistic is a count over a group of people, and no one's own data leaves the
Atlas. How calls are counted and billed is in `metering.md`. The decision is in `ADRs/data_api.md`, and the products
that came before and after it in `ADRs/agent_and_company_access.md`.

## The pieces

| Piece | Where | What it is |
|---|---|---|
| The data API | `application/apis/atlas-data-api/` | A Lambda serving `/v1` and `/mcp` for organization keys |
| Organization accounts | `application/apis/atlas-api/src/organizations/` | Asking for an account, approving it, and keys |
| The business site | `application/ui/atlas-business-ui/src/organization/` | Where an organization asks, makes keys, sets up billing and sees usage |
| The admin pages | `application/ui/atlas-of-us-ui/src/admin/` | Where an admin approves or declines organizations |
| Infrastructure | `application/infrastructure/data_api.tf` | The Lambda, its distribution and domain, the edge function and WAF rules |

## How a call moves

```
organization ──HTTPS, Bearer atlas_co_...──▶  WAF + CloudFront  ──SigV4──▶  atlas-data-api  ──▶  the graph
                                              (rate limit per key,          checks the key, counts the call,
                                               edge function)               answers from the graph
```

1. **The organization sends its key as a bearer token,** to `/v1/...` or `/mcp`.
2. **The WAF limits each key's rate,** and the edge function readies the request for CloudFront to sign, as it does for
   the api's `/mcp`.
3. **The data API finds the key's organization** and checks it's verified and has billing set up.
4. **It counts the call for billing** (`metering.md`) and answers from the graph.

## Organizations
- **A person asks for an account for an organization on the business site.** Its name resolves to the Organization of
  the same key, which may already exist from where people have worked, or a new one.
- **An admin approves or declines it.** Approved, it's verified, and the person who asked owns it.
- **The owner sets up billing** through Stripe Checkout, then **makes and revokes keys.** A key is shown once and kept as
  a hash.

## Statistics
- **Everyone with an account counts,** and the people others import into their networks don't.
- **A group under 20 people is held back, and counts are rounded to the nearest 5,** so no person can be picked out,
  including by comparing two answers.
- **Each statistic has at most one filter.**

| Statistic | What it counts |
|---|---|
| Population | People with an account |
| Skill levels | People at each level of a skill |
| Skills held with | The skills most often held by people who have a skill |
| Topic levels | People at each level of a topic |
| Trait spread | People in each band of a personality trait |
| Ability spread | People in each band of an ability |
| Organization skills | The skills most often held by people who've worked at an organization |

## Reference data
Search and read occupations, skills, topics (with their broader and narrower topics), abilities and organizations, as
the Atlas holds them.
