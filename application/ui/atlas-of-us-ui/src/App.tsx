import { lazy, Suspense } from 'react'
import './App.css'
import { Auth } from './auth/auth'
import Home from './home/home'
import { usePath } from './router'

//every page but home and auth is its own chunk, so the landing page doesn't download the scenes and the other pages
const About = lazy(() => import('./about/about'))
const Admin = lazy(() => import('./admin/admin'))
const Blog = lazy(() => import('./blog/blog'))
const Credits = lazy(() => import('./credits/credits'))
const Abilities = lazy(() => import('./abilities/abilities'))
const Characteristics = lazy(() => import('./characteristics/characteristics'))
const Personality = lazy(() => import('./personality/personality'))
const Privacy = lazy(() => import('./legal/privacy'))
const Profile = lazy(() => import('./profile/profile'))
const Resume = lazy(() => import('./resume/resume'))
const Roadmap = lazy(() => import('./roadmap/roadmap'))
const Skills = lazy(() => import('./skills/skills'))
const Social = lazy(() => import('./social/social'))
const Terms = lazy(() => import('./legal/terms'))
const Topics = lazy(() => import('./topics/topics'))

function Page({ path }: { path: string }) {
  if (path === '/login') return <Auth mode="login" />
  if (path === '/create-account') return <Auth mode="create" />
  if (path === '/reset-password') return <Auth mode="reset" />
  if (path.startsWith('/u/')) return <Profile username={decodeURIComponent(path.slice(3))} />
  if (path === '/roadmap') return <Roadmap />
  if (path === '/about') return <About />
  if (path === '/blog') return <Blog />
  if (path === '/privacy') return <Privacy />
  if (path === '/terms') return <Terms />
  if (path === '/credits') return <Credits />
  if (path === '/resume') return <Resume />
  if (path === '/admin' || path.startsWith('/admin/')) return <Admin />
  if (path === '/personality') return <Personality />
  if (path === '/skills' || path.startsWith('/skills/')) return <Skills />
  if (path === '/topics' || path.startsWith('/topics/')) return <Topics />
  if (path === '/abilities') return <Abilities />
  if (path === '/characteristics') return <Characteristics />
  if (path === '/people') return <Social />
  return <Home />
}

function App() {
  const path = usePath()

  return (
    <Suspense fallback={null}>
      <Page path={path} />
    </Suspense>
  )
}

export default App
