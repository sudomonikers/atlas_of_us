# Atlas Of Us Data

The data site, data.atlas-of-us.com: where an organization asks for an account on the data API, sets up billing, makes
keys and sees its usage, and where admins approve organizations (`documentation/architecture/data_api.md`). It's a
React and Vite app, like atlas-business-ui, in the same professional look. People sign in with their Atlas Of Us
account through atlas-api's `/api/auth`, and everything else under `/api` goes to atlas-data-api.

## Running it

```sh
npm install
npm run dev
```

It serves on port 5176, and sends `/api/auth` to the atlas-api on port 3000 and the rest of `/api` to the
atlas-data-api on port 3020, as the local stack runs them (`application/local`). `ATLAS_API` and `DATA_API` send them
elsewhere:

```sh
ATLAS_API=http://localhost:3001 DATA_API=http://localhost:3021 npm run dev
```

## Deploying it
The bucket and CloudFront are in `application/infrastructure/data_api.tf`. Once they're applied:

```sh
npm run deploy
```

It builds the app and syncs it to the `atlas-of-us-data-site` bucket, with the hashed assets cached for good and
everything else checked on every load.
