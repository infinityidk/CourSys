import { useEffect, useRef, useState } from 'react'
import { ChevronRight, Eye, University } from 'lucide-react'
import { Dialog, Empty, Loading } from '../ui'
import type { ReviewStatus } from '../api'
import type { ReviewMode as Mode } from '../bindings/ReviewMode'
import './reviews.css'

type Props = { code: string, close: () => void }

// Without a course code, attach to the sign-in already running in the native view.
export function ReviewPanel({ code, close, mode, host = '' }: { code?: string, mode: Mode, host?: string, close: () => void }) {
  const frame = useRef<HTMLDivElement>(null)
  const [status, setStatus] = useState<ReviewStatus>({ host, state: code ? 'loading' : 'ready' })
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    const ipc = window.ipc
    if (!ipc) return
    const el = frame.current!
    let opened = false
    function message(event: Event) {
      setStatus((event as CustomEvent<ReviewStatus>).detail)
    }
    const sync = () => {
      const box = el.getBoundingClientRect()
      if (!box.width || !box.height) return
      const insets = {
        left: Math.round(box.left), right: Math.round(innerWidth - box.right),
        top: Math.round(box.top), bottom: Math.round(innerHeight - box.bottom),
      }
      ipc.postMessage(JSON.stringify(code && !opened ? { action: 'open', mode, code, insets } : { action: 'resize', insets }))
      opened = true
    }
    window.addEventListener('coursys-review', message)
    // When the dialog reaches its maximum size only its position changes.
    window.addEventListener('resize', sync)
    const observer = new ResizeObserver(sync)
    observer.observe(el)
    return () => {
      observer.disconnect()
      window.removeEventListener('resize', sync)
      window.removeEventListener('coursys-review', message)
      if (code && opened) ipc.postMessage(JSON.stringify({ action: 'close' }))
    }
  }, [code, mode, attempt])

  const signingIn = status.host && status.host !== 'ncesnext.com'
  const notice = status.state === 'blocked' ? <span className="muted" role="status">此链接不属于 NCES</span> : undefined
  return <Dialog title={code ? "课程评价" : "登录 NCES"} subtitle={signingIn ? status.host : undefined} size="review-panel" tools={notice} onClose={close}>
    <div className="review-surface" ref={frame}>
      {!window.ipc ? <Empty title="请在 CourSys 桌面应用中查看评价" /> :
        status.state === 'failed' ? <Empty title="暂时无法打开 NCES">
          <button className="btn small" onClick={() => {
            setStatus({ host: '', state: 'loading' })
            setAttempt(attempt + 1)
          }}>重试</button>
        </Empty> : status.state === 'loading' && <Loading label={mode === 'campus' ? '正在登录 NCES' : '正在打开 NCES'} />}
    </div>
  </Dialog>
}

export default function Reviews(props: Props) {
  const [mode, setMode] = useState<Mode>()
  if (mode) return <ReviewPanel {...props} mode={mode} />
  return <Dialog title="课程评价" subtitle="NCES" size="review-choice" onClose={props.close}>
    <div className="review-choices">
      <button onClick={() => setMode('guest')}><Eye />访客浏览<ChevronRight /></button>
      <button onClick={() => setMode('campus')}><University />南科大 CAS 登录<ChevronRight /></button>
    </div>
  </Dialog>
}
