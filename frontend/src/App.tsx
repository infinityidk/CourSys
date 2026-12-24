import { Activity, lazy, Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { MutationCache, QueryCache, QueryClient, QueryClientProvider, useQuery, useQueryClient } from '@tanstack/react-query'
import { CircleUserRound, LogOut } from 'lucide-react'
import { ApiError, keepAlive, loadSession, post, type Account } from './api'
import { Brand, Dialog, ErrorNotice, Loading, ThemeSwitch } from './ui'
import { addOptions, emptyPlan, type CartOption, type Plan } from './planner'
import type { AgentPlan } from './bindings/AgentPlan'
import { levelName, semesterOptions } from './utils/format'
import Login from './pages/Login'
import AgentSettings from './AgentSettings'
import UpdateBanner from './UpdateBanner'

const AgentPreview = lazy(() => import('./pages/Planner/AgentPreview'))
const Timetable = lazy(() => import('./pages/Timetable'))
const Catalog = lazy(() => import('./pages/Catalog'))
const Grades = lazy(() => import('./pages/Grades'))

const tabs = [
  ['timetable', '我的课表'],
  ['schedule', '选课'],
  ['grades', '成绩单'],
] as const
type Tab = typeof tabs[number][0]
type Exit = (reason: string) => void

function Workspace({ account, exit }: { account: Account, exit: Exit }) {
  const { current, user } = account
  const [visited, setVisited] = useState<Tab[]>(['timetable'])
  const tab = visited.at(-1)!
  const scroll = useRef<Partial<Record<Tab, number>>>({})
  const [timetable, setTimetable] = useState(current)
  const [catalog, setCatalog] = useState(current)
  const [preview, setPreview] = useState<AgentPlan>()
  const [showPlanner, setShowPlanner] = useState(false)
  const [drafts, setDrafts] = useState<Record<string, Plan>>({})
  const [profile, setProfile] = useState(false)
  const [logout, setLogout] = useState(false)
  const [leaving, setLeaving] = useState(false)
  const [logoutError, setLogoutError] = useState<unknown>()
  const [offline, setOffline] = useState(false)
  const semesters = semesterOptions(current, user.grade)
  const plan = drafts[catalog] ?? emptyPlan
  const planning = {
    semester: catalog, semesters, plan,
    onSemester: setCatalog, planning: showPlanner, setPlanning: setShowPlanner,
    edit: (change: Partial<Plan>) => setDrafts(all => ({ ...all, [catalog]: { ...(all[catalog] ?? emptyPlan), ...change } })),
  }
  const hasDraft = Object.values(drafts).some(p => p.blocked.length || Object.keys(p.cart).length)

  useEffect(() => () => {
    window.ipc?.postMessage(JSON.stringify({ action: 'reset' }))
  }, [])

  useEffect(() => {
    const receive = (event: Event) => setPreview((event as CustomEvent<AgentPlan>).detail)
    window.addEventListener('coursys-preview', receive)
    return () => window.removeEventListener('coursys-preview', receive)
  }, [])

  useEffect(() => keepAlive(setOffline, exit), [exit])

  useLayoutEffect(() => {
    window.scrollTo(0, scroll.current[tab] ?? 0)
  }, [tab])

  function navigate(next: Tab) {
    if (tab === next) return
    scroll.current[tab] = window.scrollY
    setVisited([...visited.filter(id => id !== next), next])
  }

  function acceptPreview({ semester, avoidSelected }: AgentPlan, options: CartOption[]) {
    setDrafts(all => {
      const draft = all[semester] ?? { ...emptyPlan, avoidSelected }
      return { ...all, [semester]: { ...draft, cart: addOptions(draft.cart, options) } }
    })
    setCatalog(semester)
    setShowPlanner(true)
    navigate('schedule')
    setPreview(undefined)
  }

  async function signOut() {
    setLeaving(true)
    try {
      await post('/logout')
      exit('')
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) exit('')
      else setLogoutError(error)
    } finally {
      setLeaving(false)
    }
  }

  return <div className="workspace">
    <header className="site-header">
      <div className="app-bar">
        <Brand />
        <nav aria-label="主导航">{tabs.map(([id, label]) =>
          <button key={id} aria-current={tab === id ? 'page' : undefined} onClick={() => navigate(id)}>
            {label}
          </button>)}
        </nav>
        <div className="account-tools">
          <UpdateBanner />
          <AgentSettings />
          <ThemeSwitch />
          <button className="icon-btn" title="个人信息" aria-label="个人信息" onClick={() => setProfile(true)}><CircleUserRound /></button>
        </div>
      </div>
    </header>
    {visited.map(id => <Activity key={id} mode={tab === id ? 'visible' : 'hidden'}>
      <main className={'page page-' + id}>
        {offline && <div className="notice warning" role="status">暂时无法连接 TIS</div>}
        <Suspense fallback={<Loading />}>
          {id === 'timetable' && <Timetable user={user} semester={timetable} semesters={semesters} onSemester={setTimetable} />}
          {id === 'grades' && <Grades level={user.level} />}
          {id === 'schedule' && <Catalog key={catalog} {...planning} user={user} />}
        </Suspense>
      </main>
    </Activity>)}
    {preview && <Suspense fallback={null}>
      <AgentPreview key={preview.planId} plan={preview} onAccept={acceptPreview} onClose={() => setPreview(undefined)} />
    </Suspense>}
    {profile && <Dialog title="个人信息" busy={leaving} onClose={() => setProfile(false)}>
      <dl className="facts">
        <div><dt>年级</dt><dd>{user.grade ? user.grade + ' 级' : '—'}</dd></div>
        <div><dt>培养层次</dt><dd>{levelName(user.level)}</dd></div>
        <div><dt>院系</dt><dd>{user.department || '—'}</dd></div>
        <div><dt>专业</dt><dd>{user.major || '—'}</dd></div>
      </dl>
      {logoutError != null && <ErrorNotice error={logoutError} />}
      <footer><button className="btn" disabled={leaving} onClick={() => {
        if (!hasDraft) return void signOut()
        setProfile(false)
        setLogout(true)
      }}><LogOut />退出登录</button></footer>
    </Dialog>}
    {logout && <Dialog title="退出登录？" hasCancel busy={leaving} onClose={() => setLogout(false)}>
      <p>退出后将清除未导出的排课草稿。</p>
      {logoutError != null && <ErrorNotice error={logoutError} />}
      <footer><button className="btn" disabled={leaving} onClick={() => setLogout(false)}>取消</button>
        <button className="btn primary" disabled={leaving} onClick={signOut}>退出登录</button></footer>
    </Dialog>}
  </div>
}

function Gate({ reason, exit }: { reason: string, exit: Exit }) {
  const client = useQueryClient()
  const session = useQuery({
    queryKey: ['session'], staleTime: Infinity,
    queryFn: async ({ signal }) => {
      try {
        return await loadSession(signal)
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) return null
        throw error
      }
    },
  })
  if (session.isPending || session.isRefetching) return <div className="splash"><Brand /><Loading label="正在同步学期与学籍信息" /></div>
  if (session.isError) return <div className="splash"><Brand /><ErrorNotice error={session.error} retry={session.refetch} />
    <button className="link" onClick={() => client.setQueryData(['session'], null)}>返回登录</button></div>
  if (!session.data) return <Login reason={reason} onLogin={session.refetch} />
  return <Workspace account={session.data} exit={exit} />
}

function SessionRoot({ reason, exit }: { reason: string, exit: Exit }) {
  // A fresh client per login isolates data, pending requests and late errors.
  const [client] = useState(() => {
    const onError = (error: unknown) => {
      if (error instanceof ApiError && error.status === 401) exit('登录已过期，请重新登录')
    }
    return new QueryClient({
      queryCache: new QueryCache({ onError }),
      mutationCache: new MutationCache({ onError }),
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false } },
    })
  })
  return <QueryClientProvider client={client}><Gate reason={reason} exit={exit} /></QueryClientProvider>
}

export default function App() {
  const [session, setSession] = useState({ id: 0, reason: '' })
  const exit = useCallback((reason: string) => {
    setSession(active => active.id === session.id ? { id: session.id + 1, reason } : active)
  }, [session.id])
  return <SessionRoot key={session.id} reason={session.reason} exit={exit} />
}
