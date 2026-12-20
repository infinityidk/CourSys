import { useState, type FormEvent } from 'react'
import { Eye, EyeOff, ExternalLink } from 'lucide-react'
import { post } from '../api'
import { Brand, ErrorNotice, ThemeSwitch } from '../ui'

export default function Login({ onLogin, reason }: { onLogin: () => void, reason: string }) {
  const [show, setShow] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  const [missing, setMissing] = useState({ username: false, password: false })

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy) return
    const form = event.currentTarget
    const account = form.elements.namedItem('username') as HTMLInputElement
    const password = form.elements.namedItem('password') as HTMLInputElement
    const username = account.value.trim()
    setMissing({ username: !username, password: !password.value })
    setError(undefined)
    if (!username || !password.value) {
      if (!username) account.focus()
      else password.focus()
      return
    }
    setBusy(true)
    try {
      await post('/login', { username, password: password.value })
      form.reset()
      onLogin()
    } catch (error) {
      setError(error)
      password.value = ''
      setShow(false)
      password.focus()
    } finally {
      setBusy(false)
    }
  }

  return <main className="login">
    <div className="campus" aria-hidden="true" />
    <section className="login-panel">
      <ThemeSwitch />
      <form className="login-form" noValidate onSubmit={submit}>
        <div>
          <h1><Brand /></h1>
          <p className="muted">南方科技大学统一身份认证</p>
        </div>
        {error ? <ErrorNotice error={error} /> : reason && <p className="notice warning" role="status">{reason}</p>}
        <div className="login-field">
          <label htmlFor="username">学号</label>
          <div className="field">
            <input name="username" id="username" autoComplete="username" autoFocus
              spellCheck={false} required readOnly={busy} aria-invalid={missing.username}
              aria-describedby={missing.username ? 'username-error' : undefined}
              onChange={() => setMissing({ ...missing, username: false })} />
          </div>
          {missing.username && <span className="error-text" id="username-error" role="alert">请填写学号</span>}
        </div>
        <div className="login-field">
          <label htmlFor="password">密码</label>
          <div className="field">
            <input name="password" id="password" type={show ? 'text' : 'password'}
              required autoComplete="current-password" readOnly={busy} aria-invalid={missing.password}
              aria-describedby={missing.password ? 'password-error' : undefined}
              onChange={() => setMissing({ ...missing, password: false })} />
            <button className="icon-btn" type="button" aria-label={show ? '隐藏密码' : '显示密码'} onClick={() => setShow(!show)}>
              {show ? <EyeOff /> : <Eye />}
            </button>
          </div>
          {missing.password && <span className="error-text" id="password-error" role="alert">请填写密码</span>}
        </div>
        <button className="btn primary login-submit" disabled={busy}>
          {busy ? <><span className="spinner" />正在认证</> : '登录'}
        </button>
      </form>
      <div className="login-foot">
        <span>v{import.meta.env.APP_VERSION}</span>
        <a href="https://tis.sustech.edu.cn/" target="_blank" rel="noreferrer">TIS <ExternalLink /></a>
      </div>
    </section>
  </main>
}
