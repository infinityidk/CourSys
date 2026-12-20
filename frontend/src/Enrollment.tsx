import { useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { ArrowRight, Coins, RefreshCw } from 'lucide-react'
import { ApiError, catalogQuery, post, scheduleQuery } from './api'
import { capacity, coinValid, enrollmentMethod, scheduleTotals } from './academic'
import { formatSemester } from './utils/format'
import { Dialog, ErrorNotice, MeetingTimes } from './ui'
import type { Schedule } from './bindings/Schedule'
import type { EnrollmentCounts } from './bindings/EnrollmentCounts'
import type { Slot } from './bindings/Slot'

export function CapacityTable({ counts }: { counts: EnrollmentCounts }) {
  const bachelor = capacity(counts, '1')
  const graduate = capacity(counts, '2')
  return <div className="seats">
    <table>
      <thead><tr><th>类别</th><th>容量</th><th>计入容量</th><th>实际已选</th></tr></thead>
      <tbody>
        <tr><th>本科生</th><td>{bachelor.limit ?? '—'}</td><td>{bachelor.used ?? '—'}</td><td>{bachelor.actual ?? '—'}</td></tr>
        <tr><th>研究生</th><td>{graduate.limit ?? '—'}</td><td>{graduate.used ?? '—'}</td><td>{graduate.actual ?? '—'}</td></tr>
        <tr><th>男生</th><td>—</td><td>{counts.male_capacity_number ?? '—'}</td><td>{counts.male_number ?? '—'}</td></tr>
        <tr><th>女生</th><td>—</td><td>{counts.female_capacity_number ?? '—'}</td><td>{counts.female_number ?? '—'}</td></tr>
      </tbody>
    </table>
    {counts.seats && <small className="muted">教室座位数 {counts.seats}</small>}
  </div>
}

export type EnrollmentAction = {
  type: 'select' | 'quit' | 'mod'
  id: string
  name: string
  code: string
  section: string
  slots: Slot[]
  warning?: string
}
const actionLabels = { select: '选课', quit: '退课', mod: '修改学分币' }

export type EnrollmentChange = Pick<EnrollmentAction, 'type' | 'id' | 'name'> & { before: number, after: number }

export function EnrollmentDialog({ action, schedule, semester, level, onClose }: {
  action: EnrollmentAction, schedule: Schedule, semester: string, level: string,
  onClose: (change?: EnrollmentChange) => void
}) {
  const client = useQueryClient()
  const { type, id, name, code, section, slots } = action
  const method = enrollmentMethod(schedule.methods)
  const label = actionLabels[type]
  const [before] = useState(() => Number(schedule.courses.find(c => c.id === id)?.coin ?? 0))
  const [coin, setCoin] = useState(String(before))
  const [submitted, setSubmitted] = useState(false)
  const { remaining } = scheduleTotals(schedule)
  const max = Math.max(0, (remaining ?? 0) + before)
  const after = Number(coin)
  const invalid = type !== 'quit' && !coinValid(coin, max)
  const unchanged = type === 'mod' && before === after
  const canSend = !invalid && !unchanged && (type !== 'select' || !!method)

  const mutation = useMutation({
    mutationFn: async () => {
      if (!submitted) {
        const body = new URLSearchParams({ semester, id, level })
        if (type !== 'quit') body.set('coin', coin)
        if (type === 'select' && method) body.set('method', method)
        try {
          await post('/' + type, body)
        } catch (error) {
          if (!(error instanceof ApiError) || (error.status > 0 && error.status < 500)) throw error
          // The receipt may have been lost. Verify with a read, never repeat a write.
        }
        setSubmitted(true)
        if (type !== 'mod') void client.invalidateQueries({ queryKey: catalogQuery(semester).queryKey })
      }
      const query = scheduleQuery(semester)
      await client.cancelQueries({ queryKey: query.queryKey })
      const updated = await client.fetchQuery({ ...query, staleTime: 0 })
      const current = updated.courses.find(c => c.id === id)
      const confirmed = type === 'quit' ? !current : current && (type !== 'mod' || Number(current.coin ?? 0) === after)
      if (!confirmed) throw new Error('课表尚未确认变更')
    },
    onSuccess: () => onClose({ type, id, name, before, after }),
  })
  const busy = mutation.isPending
  return <Dialog title={name} hasCancel onClose={() => onClose()} busy={busy}>
    <form className="stack" onSubmit={e => { e.preventDefault(); if (!busy && (submitted || canSend)) mutation.mutate() }}>
      <div className="course-meta">
        <span>{code}</span><span>{section}</span><span className="push">{formatSemester(semester)}</span>
      </div>
      {type === 'select' && <MeetingTimes slots={slots} />}
      {type === 'quit' ? <div className="notice danger">退课后将释放名额，可能无法重新选回。</div> :
        <div className="coin-edit">
          <div className="row">
            <Coins /><label htmlFor="amount">学分币</label>
            {type === 'mod' && <span className="row muted push">{before}<ArrowRight /></span>}
            <input className={type !== 'mod' ? 'push' : ''} id="amount" type="number" inputMode="numeric" min={0} step={1} max={max}
              required value={coin} disabled={busy || submitted} onChange={e => setCoin(e.target.value)} aria-invalid={invalid} />
          </div>
          <input type="range" min={0} max={max} value={invalid ? 0 : after} disabled={!max || busy || submitted}
            aria-label="调整学分币" onChange={e => setCoin(e.target.value)} />
          <div className="row muted">
            <span>0</span>
            {invalid ? <span className="error-text">请输入 0 至 {max} 的整数</span> :
              remaining != null && <span>剩余 {remaining}{after !== before && <> <ArrowRight /> {max - after}</>}</span>}
            <span>{max}</span>
          </div>
        </div>}
      {action.warning && <div className="notice warning">{action.warning}</div>}
      {mutation.isError && <ErrorNotice error={mutation.error} />}
      <footer>
        <button className="btn" type="button" disabled={busy} onClick={() => onClose()}>{submitted ? '关闭' : '取消'}</button>
        <button className={'btn ' + (type === 'quit' && !submitted ? 'negative' : 'primary')}
          disabled={busy || (!submitted && !canSend)}>
          {busy ? <span className="spinner" /> : submitted ? <><RefreshCw />核对课表</> : '确认' + label}
        </button>
      </footer>
    </form>
  </Dialog>
}
