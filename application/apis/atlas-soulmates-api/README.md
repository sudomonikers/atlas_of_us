# atlas-soulmates-api

The soulmates spoke's API at soulmates.atlas-of-us.com: the logic of the soulmates site, matching each person with the
one person who fits them, at `/api/soulmates`. It reads the graph directly, writes the records it owns, writes the model
only through atlas-shared's resolvers, and checks who's signed in with `atlas_shared::auth`, as
`documentation/architecture/ADRs/hub_and_spokes.md` sets out. The site's other calls, signing in included, go to
atlas-api.

## Running it
The local stack runs it on port 3040 (`application/local`). Its handlers take `AuthUser` for the signed in person.

## Routes

| Route | What it serves |
|---|---|
| `GET /api/soulmates` | Whether the API is up and reaches the graph |

## Deploying it
The Lambda, and the CloudFront behavior that sends `/api/soulmates` to it, are in
`application/infrastructure/soulmates_hosting.tf`. Once they're applied:

```sh
./deploy.sh
```
