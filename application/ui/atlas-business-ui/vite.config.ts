import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

//where requests go, as business.atlas-of-us.com's CloudFront sends them: /api/business to atlas-business-api (BUSINESS_API when it's set),
//and everything else under /api to atlas-api (ATLAS_API when it's set)
const api = process.env.ATLAS_API ?? 'http://localhost:3000'
const businessApi = process.env.BUSINESS_API ?? 'http://localhost:3030'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  server: { port: 5175, proxy: { '/api/business': businessApi, '/api': api } },
})
