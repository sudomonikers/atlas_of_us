import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

//where requests go, as data.atlas-of-us.com's CloudFront sends them: signing in to atlas-api (ATLAS_API when it's set),
//and everything else under /api to atlas-data-api (DATA_API when it's set)
const api = process.env.ATLAS_API ?? 'http://localhost:3000'
const dataApi = process.env.DATA_API ?? 'http://localhost:3020'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  server: { port: 5176, proxy: { '/api/auth': api, '/api': dataApi } },
})
