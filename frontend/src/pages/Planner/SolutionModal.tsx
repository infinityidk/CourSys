import { useState } from 'react'
import { ChevronLeft, ChevronRight } from 'lucide-react'
import type { CartOption } from '../../planner'
import { Dialog, ErrorNotice, Loading } from '../../ui'
import { PAGE_SIZE } from '../../utils/solver'
import { formatSemester } from '../../utils/format'
import type { EventItem } from '../../utils/week'
import type { useSolver } from '../../useSolver'
import WeekBoard from '../../WeekBoard'

function events(option: CartOption, color: number): EventItem[] {
  const { id, name, classTeacher, groupTeacher, slots, practiceFrom } = option
  const common = { id, name, color, label: option.section }
  if (practiceFrom == null || !slots.length) {
    return [{ ...common, teacher: classTeacher, slots }]
  }
  return [
    { ...common, teacher: classTeacher, label: option.section.split(' 班')[0] + ' 班', slots: slots.slice(0, practiceFrom) },
    { ...common, teacher: groupTeacher, label: option.section + ' 实践', slots: slots.slice(practiceFrom) },
  ].filter(item => item.slots.length)
}

export default function SolutionModal({ options, semester, solver, onClose, open }: {
  options: Map<string, CartOption>, semester: string, solver: ReturnType<typeof useSolver>, onClose: () => void, open: (option: CartOption) => void
}) {
  const { result, changePage, error } = solver
  const [position, setPosition] = useState(0)
  const size = result?.solutions.length ?? 0
  const index = Math.min(position, size - 1)
  const selection = result?.solutions[index]?.ids.map(id => options.get(id)!) ?? []
  const total = selection.reduce((sum, o) => sum + Number(o.credits), 0)
  const start = (result?.page ?? 0) * PAGE_SIZE
  function move(delta: number) {
    if (!result) return
    const next = index + delta
    if (next < 0 || next >= size) {
      changePage(result.page + delta)
      setPosition(next < 0 ? PAGE_SIZE - 1 : 0)
    } else setPosition(next)
  }

  const controls = result && <div className="row solution-picker">
      {(result.limitReached || start + size > 1) && <>
        <button className="icon-btn" aria-label="上一方案" disabled={start + index <= 0} onClick={() => move(-1)}><ChevronLeft /></button>
        <select aria-label="选择方案" value={index} onChange={e => setPosition(Number(e.target.value))}>
          {result.solutions.map((_, i) => <option key={i} value={i}>方案 {start + i + 1}</option>)}
        </select>
        <span className="muted">/ {start + size}{result.limitReached && '+'}</span>
        <button className="icon-btn" aria-label="下一方案" disabled={!result.limitReached && index === size - 1} onClick={() => move(1)}><ChevronRight /></button>
        {start > 0 && <button className="link" onClick={() => { changePage(result.page - 1); setPosition(0) }}>上一批</button>}
        {result.limitReached && <button className="link" onClick={() => { changePage(result.page + 1); setPosition(0) }}>下一批</button>}
      </>}
      <span className="course-meta"><span>{selection.length} 门课</span><span>{total} 学分</span></span>
    </div>
  return <Dialog title="排课预览" subtitle={formatSemester(semester)} size="wide" onClose={onClose}>
    {error ? <ErrorNotice error={error} /> : !result ? <Loading label="正在计算排课方案" /> :
      <WeekBoard items={selection.flatMap(events)} onOpen={id => open(options.get(id)!)} controls={controls} title={formatSemester(semester) + '方案 ' + (start + index + 1)} />}
  </Dialog>
}
