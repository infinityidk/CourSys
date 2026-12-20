import { Fragment, useRef, useState } from 'react'
import { X } from 'lucide-react'
import { DAYS, TIMES } from '../../utils/format'
import { type Plan, toggleTime } from '../../planner'
import { Dialog } from '../../ui'

export default function BlockedModal({ initial, onSave, onClose }: {
  initial: Plan['blocked'], onSave: (times: Plan['blocked']) => void, onClose: () => void
}) {
  const [times, setTimes] = useState(initial)
  const drag = useRef<{ day: number, period: number, times: Plan['blocked'], fill: boolean } | null>(null)
  function paint(day: number, period: number) {
    const start = drag.current
    if (!start) return
    let next = start.times
    for (let d = Math.min(start.day,day); d <= Math.max(start.day,day); d++) {
      for (let p = Math.min(start.period,period); p <= Math.max(start.period,period); p++) {
        const active = next.some(s => s.day === d && s.period[0] === p)
        if (active !== start.fill) next = toggleTime(next,d,p)
      }
    }
    setTimes(next)
  }
  return <Dialog title="不排课时间" hasCancel size="large" onClose={onClose}>
    <div className="blocked-grid" onPointerUp={() => { drag.current = null }} onPointerCancel={() => { drag.current = null }}>
      <span>每周</span>
      {DAYS.map(day => <strong key={day}>{day}</strong>)}
      {TIMES.map(([start], i) => <Fragment key={start}>
        <span>{i + 1} 节<small>{start}</small></span>
        {DAYS.map((day, j) => {
          const period = i + 1
          const active = times.some(s => s.day === j + 1 && s.period[0] === period)
          return <button key={day} aria-label={day + '第 ' + period + ' 节'} aria-pressed={active}
            onPointerDown={e => {
              if (e.button !== 0) return
              drag.current = { day: j + 1, period, times, fill: !active }
              paint(j + 1, period)
            }}
            onPointerEnter={e => { if (e.buttons === 1) paint(j + 1, period) }}
            onClick={e => { if (!e.detail) setTimes(toggleTime(times, j + 1, period)) }}>
            {active && <X />}
          </button>
        })}
      </Fragment>)}
    </div>
    <footer>
      <button className="link" disabled={!times.length} onClick={() => setTimes([])}>清除全部</button>
      <span className="muted">每周避开 {times.length} 节</span>
      <button className="btn push" onClick={onClose}>取消</button>
      <button className="btn primary" onClick={() => onSave(times)}>保存</button>
    </footer>
  </Dialog>
}
