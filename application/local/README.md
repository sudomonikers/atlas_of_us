# The Atlas on a laptop

Everything the Atlas runs on, in docker compose, from this checkout:

| Service | What it is | Port |
|---|---|---|
| `api` | atlas-api | 3000 |
| `jobs` | atlas-jobs, taking jobs at `/jobs` and events at `/events` | 3001 |
| `data-api` | atlas-data-api | 3020 |
| `business-api` | atlas-business-api | 3030 |
| `soulmates-api` | atlas-soulmates-api | 3040 |
| `neo4j` | Neo4j, holding the `atlas` database (`neo4j` / `atlas-local`) | 7474, 7687 |
| `dynamodb` | DynamoDB Local, holding the operational records in the tables of `infrastructure/dynamodb_tables.json` | 8000 |
| `s3` | SeaweedFS, an S3-compatible store holding the evidence bucket | 9000 |

The sites run with `npm run dev`: `ui/atlas-of-us-ui` (5173) against the api, and each spoke's site against the api for
signing in and its own api: `ui/atlas-business-ui` (5175), `ui/atlas-data-ui` (5176) and `ui/atlas-soulmates-ui`
(5177).

Every service shares one network, so `localhost` inside the containers is the same as on the laptop, and
`apis/atlas-api/.env` sets up the apis both in docker and with `cargo run`. Production's settings are in
`apis/atlas-api/.env.prod`.

The apis use Cognito, Bedrock and Stripe's test mode, with the AWS profile in `AWS_PROFILE` from `~/.aws`. One-time
signup codes come back in the response. Jobs and events go to the local atlas-jobs, which runs every handler an
EventBridge rule would for an event (`HANDLERS` in `apis/atlas-jobs/src/events/mod.rs`).

## Running it

From `application/local`:

```sh
docker compose up -d --build                     # builds the apis and starts everything
docker compose logs -f api                       # follows a service's logs
docker compose exec neo4j cypher-shell -u neo4j -p atlas-local                  # a shell on Neo4j
docker compose exec -T neo4j cypher-shell -u neo4j -p atlas-local < file.cypher # runs a file, such as a migration
docker compose down                              # stops everything, keeping the data
docker compose down -v                           # removes everything with the data
```

`up --build` again rebuilds the apis with what changed.

## Production's data

```sh
docker compose run --rm --build export           # reads production's graph from Aura into atlas-export/
```

`export` reads every node, relationship, constraint and index from Aura in read-only sessions, with the credentials in
`apis/atlas-api/.env.prod`, and every item in production's DynamoDB tables with the AWS profile in `AWS_PROFILE`, and
writes them to `atlas-export/` (`atlas_data.py`). It takes about 50 minutes, most of it
the nodes' embeddings coming from Aura. The next `up` replaces everything in Neo4j and DynamoDB Local with the export, in a few minutes,
once for each export.

`atlas.backup`, a snapshot exported from the Aura console, restores as the `atlas` database on the first start, when
Neo4j's published release is the same as Aura's or newer.

Git ignores `atlas-export/` and `atlas.backup`.
