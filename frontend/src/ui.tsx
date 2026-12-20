import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { CircleAlert, Inbox, Moon, RefreshCw, Search, Sun, X } from 'lucide-react'
import type { Slot } from './bindings/Slot'
import { DAYS, formatWeeks, periodLabel } from './utils/format'
import { errorText } from './api'

export function Brand() {
  return <span className="brand"><img src="/mark.svg" alt="" width="34" height="34" />CourSys</span>
}

export function ThemeSwitch() {
  const [dark, setDark] = useState(() => document.documentElement.dataset.theme === 'dark')
  const label = dark ? '切换浅色模式' : '切换深色模式'
  return <button className="icon-btn theme-switch" title={label} aria-label={label} onClick={() => {
    const theme = dark ? 'light' : 'dark'
    document.documentElement.dataset.theme = theme
    localStorage.setItem('coursys_theme', theme)
    setDark(!dark)
  }}>{dark ? <Sun /> : <Moon />}</button>
}

export function Dialog({ title, subtitle, tools, children, onClose, size = '', busy = false, hasCancel = false }: {
  title: string, subtitle?: string, tools?: ReactNode, children: ReactNode, onClose: () => void
  size?: string, busy?: boolean, hasCancel?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const id = useId()
  useEffect(() => {
    const el = ref.current!
    el.showModal()
    if (el.querySelector('button:focus')) {
      el.querySelector('h2')?.focus({ preventScroll: true })
    }
    return () => el.close()
  }, [])
  return (
    <dialog ref={ref} className={'dialog ' + size} aria-labelledby={id}
      onCancel={e => { e.preventDefault(); if (!busy) onClose() }}
      onClick={e => { if (e.target === e.currentTarget && !busy) onClose() }}>
      <div className="dialog-inner">
        <div className="dialog-title">
          <h2 id={id} tabIndex={-1}>{title}</h2>
          {subtitle && <span className="muted">{subtitle}</span>}
          {tools}
          {!hasCancel && <button type="button" className="icon-btn push dialog-close" aria-label="关闭"
            disabled={busy} onClick={onClose}><X /></button>}
        </div>
        {children}
      </div>
    </dialog>
  )
}

export function Loading({ label = '正在加载' }: { label?: string }) {
  return <div className="placeholder" role="status"><span className="spinner" />{label}</div>
}

export function Empty({ title, children }: { title: string, children?: ReactNode }) {
  return <div className="placeholder"><Inbox size={32} /><strong>{title}</strong>{children}</div>
}

export function ErrorNotice({ error, retry }: { error: unknown, retry?: () => void }) {
  return <div className="notice danger" role="alert">
    <CircleAlert /><span>{errorText(error)}</span>
    {retry && <button className="link" onClick={retry}>重试</button>}
  </div>
}

export function Refresh({ busy, onClick }: { busy: boolean, onClick: () => void }) {
  return <button className="icon-btn" title="刷新数据" aria-label="刷新数据" disabled={busy} onClick={onClick}>
    <RefreshCw className={busy ? 'spin' : ''} />
  </button>
}

export function SearchBox({ value, onChange, placeholder }: {
  value: string, onChange: (s: string) => void, placeholder: string
}) {
  return <div className="field search-box">
    <Search />
    <input type="search" aria-label={placeholder} value={value} placeholder={placeholder}
      onChange={e => onChange(e.target.value)} onKeyDown={e => { if (e.key === 'Escape') onChange('') }} />
    {value && <button className="icon-btn" aria-label="清除搜索" onClick={() => onChange('')}><X /></button>}
  </div>
}

export function MeetingTimes({ slots, fallback = '时间待定' }: { slots: Slot[], fallback?: string }) {
  if (!slots.length) return <span className="muted">{fallback}</span>
  return <span className="meetings">
    {slots.map((s,i) => <span key={i}>
      <span>{DAYS[s.day - 1]}</span>
      <span>{periodLabel(s.period)}</span>
      <span>{formatWeeks(s.weeks)}</span>
      <span>{s.room}</span>
    </span>)}
  </span>
}
