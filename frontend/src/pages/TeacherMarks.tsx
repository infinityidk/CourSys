import { useState } from 'react'
import { ThumbsDown, Undo2 } from 'lucide-react'
import type { Course } from '../bindings/Course'
import { marked, names } from '../marks'
import { Dialog, Empty, ErrorNotice } from '../ui'
import { useMarks } from '../useMarks'

export function Teacher({ course, teacher }: { course: Course, teacher: string | null }) {
  const { index, toggle, busy } = useMarks()
  const people = Array.from(new Set(names(teacher)))
  if (!people.length) return <small>教师待定</small>
  return <div className="class-teachers">{people.map(person => {
    const active = marked(index, course.code, person)
    const action = active ? '取消不想选' : '标记为不想选'
    return <button key={person} className="teacher-mark" aria-label={person + ' ' + action} title={action}
      disabled={busy} aria-pressed={active} onClick={() => toggle({ name:course.name, code:course.code, teacher:person })}>
      {person}<ThumbsDown />
    </button>
  })}</div>
}

export function MarkList() {
  const [open, setOpen] = useState(false)
  const { list, toggle, busy, error } = useMarks()
  if (!list.length && !open) return null
  return <>
    <button className="link mark-list" onClick={() => setOpen(true)}>查看标记 {list.length}</button>
    {open && <Dialog title="不想选" onClose={() => setOpen(false)}>
      {error && <ErrorNotice error={error} />}
      {!list.length && <Empty title="暂无标记" />}
      <div className="saved-marks">{list.map(item => <div key={item.code + '/' + item.teacher}>
        <div><strong>{item.name}</strong><small>{item.code}</small></div>
        <span>{item.teacher}</span>
        <button className="icon-btn" disabled={busy} onClick={() => toggle(item)}
          aria-label={'取消标记 ' + item.code + ' ' + item.teacher} title="取消标记"><Undo2 /></button>
      </div>)}</div>
    </Dialog>}
  </>
}
