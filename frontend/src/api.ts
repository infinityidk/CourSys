import { queryOptions } from '@tanstack/react-query'
import type { CatalogResponse } from './bindings/CatalogResponse'
import type { GradesResponse } from './bindings/GradesResponse'
import type { Schedule } from './bindings/Schedule'
import type { UserInfoResponse } from './bindings/UserInfoResponse'
import type { MetaResponse } from './bindings/MetaResponse'

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

export function errorText(error: unknown) {
  return error instanceof Error ? error.message : '操作失败，请稍后重试'
}

export async function request(path: string, init: RequestInit) {
  let response: Response
  try {
    response = await fetch('/api' + path, { cache: 'no-store', ...init })
  } catch (error) {
    if (init.signal?.aborted) throw error
    throw new ApiError(0, '无法连接 CourSys，请检查客户端是否正在运行')
  }
  if (response.ok) return response
  const body = await response.json().catch(() => null)
  const fallback = response.status === 401 ? '登录已过期，请重新登录'
    : response.status === 504 ? '请求超时，请稍后重试' : '操作失败，请重试'
  throw new ApiError(response.status, typeof body?.message === 'string' ? body.message : fallback)
}

export async function get<T>(path: string, signal?: AbortSignal): Promise<T> {
  const response = await request(path, { signal })
  if (!response.headers.get('content-type')?.includes('json')) throw new ApiError(502, '客户端未返回有效数据')
  return response.json()
}

export function post(path: string, value?: unknown, signal?: AbortSignal) {
  const form = value instanceof URLSearchParams
  return request(path, {
    method: 'POST', signal,
    headers: form ? undefined : { 'Content-Type': 'application/json' },
    body: form ? value : JSON.stringify(value),
  })
}

export async function loadSession(signal: AbortSignal) {
  const [meta, user] = await Promise.all([
    get<MetaResponse>('/meta', signal),
    get<UserInfoResponse>('/user/info', signal),
  ])
  return { user, current: meta.current_semester }
}
export type Account = Awaited<ReturnType<typeof loadSession>>

type CampusStatus = { state: 'interactive' | 'signed-in' | 'failed' | 'cancelled', host?: string }
export type ReviewStatus = {
  state: CampusStatus['state'] | 'loading' | 'ready' | 'blocked' | 'prompt' | 'guest' | 'reconnect'
  host: string
}

// The native view follows the same CAS flow as a course. Show it only if
// navigation settles on a page that still needs the user's attention.
export function connectCampus(update: (state: CampusStatus) => void) {
  const ipc = window.ipc
  if (!ipc) return
  let visible = false
  let finished = false
  let reveal: ReturnType<typeof setTimeout> | undefined
  const deadline = setTimeout(() => update({ state: 'failed' }), 30_000)
  const show = (host: string) => {
    clearTimeout(deadline)
    visible = true
    update({ state: 'interactive', host })
  }
  function message(event: Event) {
    const { host, state } = (event as CustomEvent<ReviewStatus>).detail
    if (!visible && (state === 'prompt' || state === 'guest')) {
      // Allow transient redirects and the initial guest header to settle.
      reveal ??= setTimeout(() => show(host), state === 'guest' ? 4000 : 700)
      return
    }
    clearTimeout(reveal)
    reveal = undefined
    if (state === 'signed-in' || state === 'cancelled') {
      finished = true
      update({ state })
    } else if (state === 'failed' || state === 'blocked') update({ state: 'failed' })
    else if (!visible && state === 'interactive') show(host)
  }
  window.addEventListener('coursys-review', message)
  ipc.postMessage(JSON.stringify({ action: 'connect' }))
  const poll = setInterval(() => ipc.postMessage(JSON.stringify({ action: 'probe' })), 300)
  return () => {
    clearTimeout(deadline)
    clearTimeout(reveal)
    clearInterval(poll)
    window.removeEventListener('coursys-review', message)
    if (!finished) ipc.postMessage(JSON.stringify({ action: 'cancel' }))
  }
}

export function scheduleQuery(semester: string) {
  return queryOptions({
    queryKey: ['schedule', semester],
    queryFn: ({ signal }) => get<Schedule>('/schedule?semester=' + semester, signal),
    staleTime: 60_000,
  })
}

export function catalogQuery(semester: string) {
  return queryOptions({
    queryKey: ['catalog', semester],
    queryFn: ({ signal }) => get<CatalogResponse>('/catalog?semester=' + semester, signal),
    staleTime: 60_000,
  })
}

export function gradesQuery(level: string) {
  return queryOptions({
    queryKey: ['grades', level],
    queryFn: ({ signal }) => get<GradesResponse>('/grades?level=' + encodeURIComponent(level), signal),
    staleTime: 300_000,
  })
}

// Never overlap heartbeats. Verify one transient failure before displaying a
// warning and check more frequently until TIS responds again.
export function keepAlive(setOffline: (value: boolean) => void, exit: (reason: string) => void) {
  const controller = new AbortController()
  const interval = 290_000
  let failures = 0
  let timer = setTimeout(check, interval)
  async function check() {
    try {
      await post('/online', undefined, controller.signal)
      if (controller.signal.aborted) return
      failures = 0
      setOffline(false)
    } catch (error) {
      if (controller.signal.aborted) return
      if (error instanceof ApiError && error.status === 401) return exit('登录已过期，请重新登录')
      if (++failures >= 2) setOffline(true)
    }
    timer = setTimeout(check, failures === 0 ? interval : failures === 1 ? 5000 : 30_000)
  }
  return () => { controller.abort(); clearTimeout(timer) }
}
