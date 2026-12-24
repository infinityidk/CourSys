import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Plug } from 'lucide-react'
import { connectCampus, get, post, type ReviewStatus } from './api'
import { Dialog, ErrorNotice, Loading } from './ui'
import type { AgentStatus } from './bindings/AgentStatus'
import { ReviewPanel } from './pages/Reviews'
import './agent.css'

const campusText = {
  idle: '',
  pending: '登录中…',
  interactive: '待验证',
  'signed-in': '已登录',
  cancelled: '已取消',
  failed: '登录失败',
}

export default function AgentSettings() {
  const [open, setOpen] = useState(false)
  const [login, setLogin] = useState<{ state: keyof typeof campusText, host?: string }>({ state: 'idle' })
  const connecting = login.state === 'pending' || login.state === 'interactive'
  useEffect(() => {
    if (connecting) return connectCampus(setLogin)
  }, [connecting])
  const client = useQueryClient()
  const { data, error, refetch } = useQuery({
    queryKey: ['agent'], staleTime: Infinity,
    queryFn: ({ signal }) => get<AgentStatus>('/agent', signal),
  })
  const campusEnabled = data?.enabled && data.mode === 'campus'
  useEffect(() => {
    if (!campusEnabled || !window.ipc) return
    function reconnect(event: Event) {
      if ((event as CustomEvent<ReviewStatus>).detail.state === 'reconnect') setLogin({ state: 'pending' })
    }
    window.addEventListener('coursys-review', reconnect)
    return () => window.removeEventListener('coursys-review', reconnect)
  }, [campusEnabled])
  const update = useMutation({
    mutationFn: async (settings: Pick<AgentStatus, 'enabled' | 'mode'>): Promise<AgentStatus> =>
      (await post('/agent', settings)).json(),
    onSuccess: value => client.setQueryData(['agent'], value),
    onError: () => { void refetch() },
  })
  const busy = update.isPending
  function choose(mode: AgentStatus['mode']) {
    if (!data) return
    if (mode === 'guest') setLogin({ state: 'idle' })
    const signIn = () => {
      if (mode === 'campus' && window.ipc) setLogin({ state: 'pending' })
    }
    if (mode === data.mode) signIn()
    else update.mutate({ enabled: data.enabled, mode }, {
      onSuccess: result => { if (!result.error) signIn() },
    })
  }
  const label = data?.enabled ? 'MCP 已开启' : data?.error ? 'MCP 配置异常' : 'MCP 设置'
  return <>
    <button className={'icon-btn agent-button' + (data?.enabled ? ' enabled' : data?.error ? ' warning' : '')}
      title={label} aria-label={label} onClick={() => setOpen(true)}><Plug />MCP</button>
    {open && <Dialog title="MCP" subtitle="仅查询与排课预览" busy={busy} onClose={() => setOpen(false)}>
      {error ? <ErrorNotice error={error} retry={refetch} /> : !data ? <Loading /> : <>
        <div className="agent-option">
          <strong>Codex</strong>
          <button type="button" role="switch" aria-label="连接 Codex" aria-checked={data.enabled}
            title="自动配置，新会话生效，退出时移除"
            className="agent-switch" disabled={busy}
            onClick={() => {
              if (data.enabled && connecting) setLogin({ state: 'idle' })
              update.mutate({ enabled: !data.enabled, mode: data.mode })
            }}><span /></button>
        </div>
        <div className="agent-option">
          <div className="row"><strong>NCES</strong>
            {data.mode === 'campus' && <span className="muted" role="status">
              {window.ipc ? campusText[login.state] : '仅限桌面端'}
            </span>}
          </div>
          <div className="row" role="group" aria-label="NCES 评价来源">
            {(['guest', 'campus'] as const).map(mode => <button key={mode} className="chip"
              disabled={busy || (mode === 'campus' && connecting)} aria-pressed={mode === data.mode}
              onClick={() => choose(mode)}>{mode === 'guest' ? '访客' : '校园账号'}</button>)}
          </div>
        </div>
        {data.error && <div role="alert" className="notice warning">{data.error}</div>}
        {update.error && <ErrorNotice error={update.error} />}
        <p className="muted">学籍、已修课和课表等查询结果可能发给模型。</p>
      </>}
    </Dialog>}
    {login.state === 'interactive' && <ReviewPanel mode="campus" host={login.host}
      close={() => setLogin({ state: 'cancelled' })} />}
  </>
}
