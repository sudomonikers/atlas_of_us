# atlas-business-api

The business spoke's API at business.atlas-of-us.com: the logic of the business site, putting a person's map to work, at
`/api/business`. It reads the graph directly, writes the records it owns, writes the model only through atlas-shared's
resolvers, and checks who's signed in with `atlas_shared::auth`, as `documentation/architecture/ADRs/hub_and_spokes.md`
sets out. The site's other calls, signing in included, go to atlas-api.

## Running it
The local stack runs it on port 3030 (`application/local`). Its handlers take `AuthUser` for the signed in person.

## Routes

| Route | What it serves |
|---|---|
| `GET /api/business` | Whether the API is up and reaches the graph |

## Deploying it
The Lambda, and the CloudFront behavior that sends `/api/business` to it, are in
`application/infrastructure/business_hosting.tf`. Once they're applied:

```sh
./deploy.sh
```
