# atlas-data-api

The data API at data.atlas-of-us.com: the Atlas's reference data and population statistics for organizations, over a
versioned REST API under `/v1` and over MCP at `/mcp`. How it works is in `documentation/architecture/data_api.md`, and
why in `documentation/architecture/ADRs/data_api.md`.

## Running it

```sh
source ../atlas-api/.env
cargo run
```

It serves on port 3020, or `PORT`. It reads the graph at `NEO4J_URI` and embeds search text with Bedrock, using the
default AWS credentials.

A key goes in `Authorization: Bearer atlas_co_...`. Organizations make keys on the business site once an admin has
approved them and they've set up billing.

The graph has few people while the Atlas is young, so most statistics are held back at the minimum group of 20. A debug
build reads `STATS_MIN_GROUP` to try them with a smaller one:

```sh
STATS_MIN_GROUP=1 cargo run
```

## Routes

| Route | MCP tool |
|---|---|
| `GET /v1/occupations?q=`, `/v1/occupations/{id}` | `search_occupations`, `get_occupation` |
| `GET /v1/skills?q=`, `/v1/skills/{id}` | `search_skills`, `get_skill` |
| `GET /v1/topics?q=`, `/v1/topics/{id}` | `search_topics`, `get_topic` |
| `GET /v1/abilities`, `/v1/abilities/{id}` | `list_abilities`, `get_ability` |
| `GET /v1/organizations?q=` | `search_organizations` |
| `GET /v1/stats/population` | `population` |
| `GET /v1/stats/skills/{id}/levels`, `/v1/stats/skills/{id}/held-with` | `skill_levels`, `skills_held_with` |
| `GET /v1/stats/topics/{id}/levels` | `topic_levels` |
| `GET /v1/stats/traits/{name}`, `/v1/stats/abilities/{id}` | `trait_spread`, `ability_spread` |
| `GET /v1/stats/organizations/{id}/skills` | `organization_skills` |

## Billing in Stripe
Calls are billed on a metered price, set up once in Stripe's dashboard:

1. **A meter** with the event name `api_calls`, summing the events' `value`, with the customer in
   `stripe_customer_id`.
2. **A recurring price on that meter,** monthly, with graduated tiers: the first tier at $0 for the free allowance, and
   the price per call after it. Give it the lookup key `api_calls`.
3. **The Stripe key atlas-api uses** needs Checkout Sessions (write), Prices (read), Subscriptions (read) and Customer
   portal (write). **The one atlas-jobs uses** needs Billing Meter Events (write).

The allowance and the price change in Stripe alone, by making a new price and moving the lookup key to it.

## Deploying it
The Lambda, its CloudFront distribution and the DNS are in `application/infrastructure/data_api.tf`. Once they're
applied:

```sh
./deploy.sh
```
