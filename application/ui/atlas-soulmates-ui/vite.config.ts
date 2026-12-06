import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

//where requests go, as soulmates.atlas-of-us.com's CloudFront sends them: /api/soulmates to atlas-soulmates-api (SOULMATES_API when it's set),
//and everything else under /api to atlas-api (ATLAS_API when it's set)
const api = process.env.ATLAS_API ?? 'http://localhost:3000'
const soulmatesApi = process.env.SOULMATES_API ?? 'http://localhost:3040'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  server: { port: 5177, proxy: { '/api/soulmates': soulmatesApi, '/api': api } },
})
