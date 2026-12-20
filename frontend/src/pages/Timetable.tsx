import { useEffect, useState, type ReactNode } from 'react'
import { useQuery } from '@tanstack/react-query'
import { ArrowRight, CalendarDays, Check, ChevronRight, Coins, List, MapPin, UserRound } from 'lucide-react'
import { scheduleQuery } from '../api'
import { scheduleTotals } from '../academic'
import type { UserInfoResponse } from '../bindings/UserInfoResponse'
import type { ScheduleResponse } from '../bindings/ScheduleResponse'
import type { Schedule } from '../bindings/Schedule'
import { CapacityTable, EnrollmentDialog, type EnrollmentAction, type EnrollmentChange } from '../Enrollment'
import { DAYS, formatCredits, formatSemester, formatWeeks, groupLabel, periodLabel, slotTime } from '../utils/format'
import { Dialog, Empty, ErrorNotice, Loading, MeetingTimes, Refresh } from '../ui'
import SemesterSelector, { type TermProps } from '../SemesterSelector'
import WeekBoard from '../WeekBoard'
import './timetable.css'

function CourseDetail({ course, schedule, onManage, onClose }: {
  course: ScheduleResponse, schedule: Schedule, onManage: (action: EnrollmentAction) => void, onClose: () => void
}) {
  const canEdit = schedule.methods.some(m => m.open && (!course.method || course.method === m.code))
  const label = groupLabel(course.class, course.group)
  function manage(type: 'mod' | 'quit') {
    onManage({ type, id: course.id, name: course.name, code: course.code, section: label, slots: course.slots })
  }
  const method = schedule.methods.find(m => m.code === course.method)
  const meta = [
    ['开课院系', course.department], ['课程类别', course.category], ['课程性质', course.nature],
    ['授课语言', course.language], ['成绩类型', course.grade_type], ['选课方式', method?.name],
  ]
  return <Dialog title={course.name} onClose={onClose} size="medium">
    <div className="row course-byline">
      <span>{course.code}</span><span>{label}</span><span>{formatCredits(course.credits)} 学分</span>
      {course.effective !== null && <span className={'badge ' + (course.effective ? 'success' : 'warning')}>{course.effective ? '已生效' : '未生效'}</span>}
      <span className="row push"><Coins />{course.coin || 0} 学分币</span>
    </div>
    <div className="row"><UserRound />{course.teacher || '授课教师待定'}</div>
    <div className="meeting-list">{course.slots.length ? course.slots.map((slot,i) =>
      <div key={i} className="meeting-line">
        <strong>{DAYS[slot.day - 1]}</strong>
        <span>{slotTime(slot.period)}<small>{periodLabel(slot.period)}</small></span>
        <span className="muted">{formatWeeks(slot.weeks)}</span>
        <span className="row"><MapPin />{slot.room || '教室待定'}</span>
      </div>) : '上课时间待定'}</div>
    <details className="disclosure"><summary>课程信息</summary>
      <dl className="facts">{meta.map(([key,value]) => value && <div key={key}><dt>{key}</dt><dd>{value}</dd></div>)}</dl>
      {course.info && <p className="muted">{course.info}</p>}
    </details>
    <details className="disclosure"><summary>选课人数与容量</summary><CapacityTable counts={course.counts} /></details>
    <footer>
      <button className="btn" disabled={!canEdit} title={!canEdit ? '未开放学分币调整' : undefined}
        onClick={() => manage('mod')}>修改学分币</button>
      <button className="btn negative" disabled={!course.can_drop} title={!course.can_drop ? '当前不可退课' : undefined}
        onClick={() => manage('quit')}>退课</button>
    </footer>
  </Dialog>
}

function CoinChange({ change }: { change: EnrollmentChange }) {
  return <span className="coin-change" role="status" aria-label={'学分币从 ' + change.before + ' 改为 ' + change.after}>
    {change.before}<ArrowRight /><strong>{change.after}</strong><Check />
  </span>
}

function Contents({ schedule, semester, level, list, tools }: {
  schedule: Schedule, semester: string, level: string, list: boolean, tools: ReactNode
}) {
  const [category, setCategory] = useState('')
  const [details, setDetails] = useState('')
  const [action, setAction] = useState<EnrollmentAction>()
  const [change, setChange] = useState<EnrollmentChange>()
  useEffect(() => {
    if (!change) return
    const timer = setTimeout(() => setChange(undefined), 4000)
    return () => clearTimeout(timer)
  }, [change])
  const { courses, total_coin } = schedule
  const current = courses.find(c => c.id === details)
  const categories = Array.from(new Set(courses.map(c => c.category).filter(Boolean)))
  const selection = list && categories.includes(category) ? category : ''
  const visible = courses.map((course, color) => ({...course, color})).filter(c => !selection || c.category === selection)

  const { credits, remaining } = scheduleTotals(schedule, visible)
  const filter = list && categories.length > 1 && <select aria-label="课程类别" value={selection} onChange={e => setCategory(e.target.value)}>
    <option value="">全部类别</option>
    {categories.map(c => <option key={c} value={c}>{c}</option>)}
  </select>
  const controls = <>{tools}{filter}</>
  return <div className="stack">
    {!courses.length && <div className="section-heading">{tools}</div>}
    {change && (change.type === 'quit' || !list || !visible.some(c => c.id === change.id)) &&
      <div className="result-pop" role="status">{change.name}{change.type === 'quit' ?
        <span className="coin-change"><Check />已退课</span> : <CoinChange change={change} />}</div>}
    {!courses.length ? <div className="panel"><Empty title="这个学期暂无已选课程" /></div> :
      list ? <>
        <div className="section-heading">
          {controls}
          <span className="course-meta"><span>{visible.length} 门课</span><span>{credits} 学分</span></span>
          {total_coin != null && <span className="row balance muted" title="剩余学分币"><Coins />剩余 {remaining} / {total_coin}
            <span className="bar"><i style={{width: (remaining ?? 0) * 100 / (total_coin || 1) + '%'}} /></span></span>}
        </div>
        <div className="panel enrolled-list">
          {visible.map(c => <button className="enrolled" key={c.id} onClick={() => setDetails(c.id)}>
            <span className={'enrolled-name tone-' + c.color % 8}>
              <strong>{c.name}</strong>
              <span className="course-meta"><span>{c.code}</span><span>{groupLabel(c.class, c.group)}</span><span>{formatCredits(c.credits)} 学分</span></span>
            </span>
            <span>{c.teacher || '教师待定'}<small>{c.category} {c.nature}</small></span>
            <MeetingTimes slots={c.slots} />
            {change?.id === c.id ? <CoinChange change={change} /> :
              <span className="row coin-count" title="已投学分币"><Coins />{c.coin || 0}</span>}
            <ChevronRight />
          </button>)}
        </div>
      </> : <WeekBoard items={visible} title={formatSemester(semester) + '课表'} onOpen={setDetails} controls={controls} />}
    {current && <CourseDetail course={current} schedule={schedule} onClose={() => setDetails('')}
      onManage={next => { setDetails(''); setAction(next); setChange(undefined) }} />}
    {action && <EnrollmentDialog action={action} schedule={schedule} semester={semester} level={level}
      onClose={result => { setAction(undefined); if (result) setChange(result); else setDetails(action.id) }} />}
  </div>
}

export default function Timetable({user, ...term}: TermProps & { user: UserInfoResponse }) {
  const query = useQuery(scheduleQuery(term.semester))
  const [list, setList] = useState(false)
  const tools = <>
      <h1 className="sr-only">我的课表</h1>
      <SemesterSelector {...term} />
      <Refresh busy={query.isFetching} onClick={query.refetch} />
      <div className="view-toggle" role="group" aria-label="课表视图">
        <button className="icon-btn" title="周课表" aria-label="周课表" aria-pressed={!list}
          onClick={() => setList(false)}><CalendarDays /></button>
        <button className="icon-btn" title="课程列表" aria-label="课程列表" aria-pressed={list}
          onClick={() => setList(true)}><List /></button>
      </div>
  </>
  return <>
    {!query.data && <div className="section-heading">{tools}</div>}
    {query.isPending && <Loading label="正在获取课表" />}
    {query.isError && <ErrorNotice error={query.error} retry={query.refetch} />}
    {query.data && <Contents key={term.semester} list={list} tools={tools} schedule={query.data} semester={term.semester} level={user.level} />}
  </>
}
