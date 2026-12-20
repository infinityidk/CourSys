import { lazy, Suspense, useId, useLayoutEffect, useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { BookOpen, Check, ChevronDown, MessageSquareText, RotateCw } from 'lucide-react'
import { capacity, enrollmentMethod, forbidden, prerequisiteStatus } from '../academic'
import { get, post } from '../api'
import type { CatalogResponse } from '../bindings/CatalogResponse'
import type { Class } from '../bindings/Class'
import type { Course } from '../bindings/Course'
import type { Dependency } from '../bindings/Dependency'
import type { Group } from '../bindings/Group'
import type { Schedule } from '../bindings/Schedule'
import type { UserInfoResponse } from '../bindings/UserInfoResponse'
import { CapacityTable, EnrollmentDialog, type EnrollmentAction } from '../Enrollment'
import { marked } from '../marks'
import { useMarks } from '../useMarks'
import { Teacher } from './TeacherMarks'
import { cartOption } from '../planner'
import PlanToggle, { type PlanActions } from './Planner/PlanToggle'
import { createMask, hasConflict } from '../utils/bitwise'
import { groupLabel, levelName } from '../utils/format'
import { Dialog, ErrorNotice, MeetingTimes } from '../ui'

const Syllabus = lazy(() => import('./Reader'))

type Props = {
  onReview: (code: string) => void
  course: Course
  target?: string
  user: UserInfoResponse
  semester: string
  schedule?: Schedule
  passed?: Set<string>
  selectedMask: bigint
  actions: PlanActions
}

function Prerequisites({ course, semester, passed }: Pick<Props, 'course' | 'semester' | 'passed'>) {
  const { id, dependencies } = course
  const [show, setShow] = useState(false)
  const detailId = useId()
  const client = useQueryClient()
  const queryKey = ['dependencies', id]
  function cache(value: Dependency[][]) {
    client.setQueriesData<CatalogResponse>({ queryKey: ['catalog'] }, data => {
      if (!data?.courses.some(c => c.id === id)) return
      return { ...data, courses: data.courses.map(c => c.id === id ? { ...c, dependencies: value } : c) }
    })
  }
  const query = useQuery({
    queryKey,
    enabled: dependencies == null,
    queryFn: async ({ signal }) => {
      const result = await get<Dependency[][]>('/dependencies?' + new URLSearchParams({ semester, id }), signal)
      cache(result)
      return result
    },
  })
  const refresh = useMutation({
    mutationFn: async (): Promise<Dependency[][]> => (await post('/update', { semester, id })).json(),
    onSuccess: value => {
      client.setQueryData(queryKey, value)
      cache(value)
      if (!value.length) setShow(false)
    },
  })
  const deps = dependencies ?? query.data
  const status = prerequisiteStatus(deps ?? null, passed)
  const busy = query.isFetching || refresh.isPending
  const text = status === 'met' ? '先修已满足' : status === 'missing' ? '缺少先修' :
    status === 'none' ? '无先修要求' : busy ? '查询中' : '先修要求'
  const expanded = show && !!deps?.length
  const error = refresh.error ?? (deps ? null : query.error)
  return <>
    {deps?.length ? <button className={'link prereq ' + status} aria-expanded={expanded}
      aria-controls={expanded ? detailId : undefined} onClick={() => setShow(!show)}>
      {text}<ChevronDown />
    </button> : <span className="prereq">{text}</span>}
    {expanded && <div className="prereq-details" id={detailId}>
      {deps.map((group, i) => <div className="prereq-clause" key={i}>
        {i > 0 && <span className="muted">且</span>}
        {group.map(d => <span className="prereq-item" key={d.code}>
          <span className="course-code">{d.code}</span><span>{d.name}</span>
          {passed?.has(d.code) && <Check aria-label="已修通过" className="good-text" />}
        </span>)}
      </div>)}
    </div>}
    {!error && (expanded || status === 'none') && <button type="button" className="icon-btn prereq-refresh"
      aria-label="更新先修要求" title="更新先修要求" disabled={busy} onClick={() => refresh.mutate()}>
      <RotateCw className={busy ? 'spin' : ''} />
    </button>}
    {error && <ErrorNotice error={error} retry={refresh.error ? () => refresh.mutate() : query.refetch} />}
  </>
}

function Seats({ group, level }: { group: Group, level: string }) {
  const [open, setOpen] = useState(false)
  const { limit, used, full } = capacity(group.counts, level)
  return <>
    <button className={'seats-short' + (full ? ' full' : '')} onClick={() => setOpen(true)}
      aria-label={levelName(level) + '选课人数 ' + (used ?? '未知') + ' / ' + (limit ?? '未知')} title="选课人数与容量">
      <span>{used ?? '—'} / {limit ?? '—'}</span>
      {limit != null && used != null && <span className="bar"><i style={{width: Math.min(100, limit ? used / limit * 100 : 100) + '%'}} /></span>}
    </button>
    {open && <Dialog title="选课人数与容量" onClose={() => setOpen(false)}><CapacityTable counts={group.counts} /></Dialog>}
  </>
}

function SectionInfo({ section: s }: { section: Class }) {
  const details = [['开课院系',s.department], ['授课语言',s.language], ['限选',s.allowed], ['禁选',s.denied], ['选课要求',s.info], ['备注',s.note]]
  if (!details.some(([,v]) => v)) return null
  return <details className="disclosure section-info">
    <summary>{s.allowed || s.denied || s.info ? '选课限制与说明' : '教学班说明'}</summary>
    <dl className="facts">{details.map(([key, value]) => value && <div key={key}><dt>{key}</dt><dd>{value}</dd></div>)}</dl>
  </details>
}

export default function CourseOptions({ course, onReview, target, user, semester, schedule, passed, selectedMask, actions }: Props) {
  const { index } = useMarks()
  const [reading, setReading] = useState(false)
  const [action, setAction] = useState<EnrollmentAction>()
  const panel = useRef<HTMLDivElement>(null)
  const revealed = useRef(false)
  useLayoutEffect(() => {
    if (revealed.current) return
    const el = panel.current!
    const frame = requestAnimationFrame(() => {
      revealed.current = true
      if (target) {
        el.querySelector('[data-target]')?.scrollIntoView({ block: 'nearest' })
        return
      }
      const list = el.closest('.course-list')
      if (list && el.getBoundingClientRect().bottom > list.getBoundingClientRect().bottom) {
        el.parentElement?.scrollIntoView({ block: 'start' })
      }
    })
    return () => cancelAnimationFrame(frame)
  }, [target])
  const enabled = schedule && enrollmentMethod(schedule.methods)
  function optionRow(section: Class, group: Group, restricted: boolean) {
    const option = cartOption(course, section, group)
    const { id, slots } = option
    const multi = group.seq !== '0'
    const selected = schedule?.courses.some(c => c.id === id)
    const mask = createMask(slots)
    const same = !selected && schedule?.courses.find(c => c.code === course.code)
    const conflicts = !selected && hasConflict(mask, selectedMask)
      ? schedule?.courses.filter(c => c.code !== course.code && hasConflict(mask, createMask(c.slots))).map(c => c.name) : []
    const conflict = conflicts?.length ? '与' + conflicts.join('、') + '冲突' : undefined
    const times = multi ? group.slots : section.slots
    const label = groupLabel(section.seq, group.seq)
    const disliked = marked(index, course.code, section.teacher, group.teacher)
    const warning = [disliked && '此班组已标记为不想选', same && '已选本课 ' + groupLabel(same.class, same.group), restricted && '不符合选课限制', conflict,
      capacity(group.counts,user.level).full && '班组已满',
      prerequisiteStatus(course.dependencies, passed) === 'missing' && '缺少先修课程'].filter(Boolean).join('，')
    return <div key={id} data-target={target === id || undefined} className={'class-row' + (multi ? ' practice' : '')}>
      <div>
        <strong>{multi ? group.seq + ' 组' : label}</strong>
        <Teacher course={course} teacher={multi ? group.teacher : section.teacher} />
      </div>
      <div>
        <MeetingTimes slots={times} fallback={multi ? '随班上课' : '时间待定'} />
        {conflict && <small className="conflict">{conflict}</small>}
        {!multi && <SectionInfo section={section} />}
      </div>
      <Seats group={group} level={user.level} />
      <div className="row class-actions">
        {selected ? <span className="badge success"><Check />已选</span> : enabled &&
          <button className={disliked ? "btn small" : "btn small primary"} onClick={() => setAction({
            type: 'select', id, name: course.name, code: course.code, section: label, slots, warning,
          })}>选课</button>}
        <PlanToggle scope="group" label={label} options={[option]} actions={actions} />
      </div>
    </div>
  }
  return <div className="course-options" ref={panel}>
    <div className="row course-resources">
      {(course.category || course.nature) && <span className="course-meta">
        {course.category && <span>{course.category}</span>}
        {course.nature && !course.category.includes(course.nature) && <span>{course.nature}</span>}
      </span>}
      <button className="link" onClick={() => setReading(true)}><BookOpen />课程大纲</button>
      <button className="link" onClick={() => onReview(course.code)}><MessageSquareText />课程评价</button>
      <Prerequisites course={course} semester={semester} passed={passed} />
    </div>
    {course.classes.map(section => {
      const restricted = forbidden(section.allowed, section.denied, user)
      const multi = section.groups.some(g => g.seq !== '0')
      const options = section.groups.map(g => cartOption(course, section, g))
      return <div className="teaching-class" key={section.seq}>
        {restricted && <span className="badge warning">不符合选课限制</span>}
        {multi && <div className="class-row main-class">
          <div><strong>{section.seq} 班</strong><Teacher course={course} teacher={section.teacher} /></div>
          <div><MeetingTimes slots={section.slots} /><SectionInfo section={section} /></div>
          {options.length > 1 && <PlanToggle scope="section" label={section.seq} options={options} actions={actions} />}
        </div>}
        {section.groups.map(g => optionRow(section, g, restricted))}
      </div>
    })}
    {reading && <Suspense><Syllabus course={course} close={() => setReading(false)} /></Suspense>}
    {action && schedule && <EnrollmentDialog action={action} semester={semester} level={user.level} schedule={schedule}
      onClose={() => setAction(undefined)} />}
  </div>
}
