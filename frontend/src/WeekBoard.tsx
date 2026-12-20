import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Check, ChevronLeft, ChevronRight, ImageDown } from 'lucide-react'
import { DAYS, TIMES, formatWeeks, formatSlot, periodLabel } from './utils/format'
import { weekLayout, type EventItem } from './utils/week'
import { ErrorNotice } from './ui'
import { post } from './api'
import './week.css'

interface BoardProps {
  items: EventItem[]
  title: string
  controls?: ReactNode
  onOpen?: (id: string) => void
}

export default function WeekBoard({ items, title, onOpen, controls }: BoardProps) {
  const [selected, setSelected] = useState(0)
  const [saving, setSaving] = useState(false)
  const [saved, setSaved] = useState(false)
  const [error, setError] = useState<unknown>()
  const board = useRef<HTMLDivElement>(null)
  const [highlight, setHighlight] = useState('')
  const weeks = Math.max(1, ...items.flatMap(item => item.slots.flatMap(s => s.weeks)))
  const week = Math.min(weeks, selected)
  const clusters = weekLayout(items, week)
  const days = items.some(item => item.slots.some(s => s.day > 5)) ? DAYS : DAYS.slice(0, 5)
  const unscheduled = items.filter(item => !item.slots.length)
  const allWeeks = weeks === 1 ? '全部周' : '1–' + weeks + ' 周'
  const label = week ? '第 ' + week + ' 周' : allWeeks

  useEffect(() => {
    if (!saved) return
    const timer = setTimeout(() => setSaved(false), 2500)
    return () => clearTimeout(timer)
  }, [saved])

  async function save() {
    if (!board.current || saving) return
    const node = board.current.cloneNode(true) as HTMLDivElement
    node.classList.add('printing')
    node.setAttribute('aria-hidden', 'true')
    setSaving(true)
    setSaved(false)
    setError(undefined)
    try {
      const { toPng } = await import('html-to-image')
      document.body.append(node)
      const data = await toPng(node, {
        style: { position: 'static' },
        width: node.scrollWidth, height: node.scrollHeight, pixelRatio: 2, skipFonts: true,
        backgroundColor: getComputedStyle(node).backgroundColor,
      })
      const result = await post('/export/image', { data, filename: title + ' ' + label + '.png' })
      setSaved(result.status !== 204)
    } catch (err) {
      setError(err)
    } finally {
      node.remove()
      setSaving(false)
    }
  }

  return <div className="week-board">
    <div className="section-heading week-tools">
      {controls}
      <div className="row week-picker">
        <button className="icon-btn" title="上一周" disabled={!week || saving} aria-label="上一周" onClick={() => setSelected(week - 1)}><ChevronLeft /></button>
        <select aria-label="教学周" value={week} disabled={saving} onChange={e => setSelected(Number(e.target.value))}>
          <option value={0} aria-label="全部教学周">{allWeeks}</option>
          {Array.from({length: weeks}, (_, i) => <option key={i} value={i + 1}>第 {i + 1} 周</option>)}
        </select>
        <button className="icon-btn" title="下一周" disabled={week >= weeks || saving} aria-label="下一周" onClick={() => setSelected(week + 1)}><ChevronRight /></button>
      </div>
      {!clusters.length && <span className="muted" role="status">该时段暂无课程</span>}
      <button className="icon-btn push" title="导出图片" aria-label="导出图片" aria-live="polite" onClick={save} disabled={saving}>{saved ? <Check className="good-text" /> : saving ? <span className="spinner" /> : <ImageDown />}<span className="sr-only">{saving ? '生成中' : saved ? '图片已保存' : '导出图片'}</span></button>
    </div>
    {error != null && <ErrorNotice error={error} />}
    <div className="week-scroll panel">
      <div className="week-sheet" ref={board}>
        <div className="week-caption print-only">{title}<span>{label}</span></div>
        <div className="week-grid" style={{ gridTemplateColumns: 'var(--gutter) repeat(' + days.length + ',minmax(0,1fr))' }}>
          <div className="week-head week-index">节次</div>
          {days.map(day => <div className="week-head" key={day}>{day}</div>)}
          {TIMES.map(([start, end], i) =>
            <div className="week-row" key={start}>
              <div className="week-index" style={{gridRow: i + 2, gridColumn: 1}}>
                <strong>{i + 1}</strong><small>{start}<br />{end}</small>
              </div>
              {days.map((day, col) => <div key={day} className="week-cell" style={{gridRow: i + 2, gridColumn: col + 2}} />)}
            </div>)}
          {clusters.map(({ day, start, end, lessons }) =>
            <div className={lessons.length > 1 ? "week-cluster shared" : "week-cluster"} key={day + '-' + start} style={{gridColumn: day + 1, gridRow: (start + 1) + ' / span ' + (end - start + 1)}}>
              {lessons.map(({item,slot}, index) => {
                const Element = onOpen ? 'button' : 'div'
                const partial = slot.weeks.length !== weeks
                const offset = start !== slot.period[0] || end !== slot.period[1]
                const note = [offset && periodLabel(slot.period), !week && partial && formatWeeks(slot.weeks)].filter(Boolean).join('  ')
                return <Element key={index} className={'week-lesson tone-' + item.color % 8}
                  data-highlight={highlight === item.id || undefined}
                  onMouseEnter={() => setHighlight(item.id)} onMouseLeave={() => setHighlight('')}
                  onFocus={() => setHighlight(item.id)} onBlur={() => setHighlight('')}
                  title={[item.name, item.teacher, formatSlot(slot)].filter(Boolean).join('\n')}
                  onClick={onOpen ? () => onOpen(item.id) : undefined}>
                  <strong>{item.name}</strong>
                  {item.label && <small>{item.label}</small>}
                  <span>{slot.room || '教室待定'}</span>
                  {item.teacher && <small className="print-only">{item.teacher}</small>}
                  {note && <small className="lesson-note">{note}</small>}
                </Element>
              })}
            </div>)}
        </div>
        {unscheduled.length > 0 && <div className="row week-caption">时间待定
          {unscheduled.map(i => onOpen ?
            <button key={i.id} className="link" onClick={() => onOpen(i.id)}>{i.name}</button> : <span key={i.id}>{i.name}</span>)}
        </div>}
      </div>
    </div>
  </div>
}
