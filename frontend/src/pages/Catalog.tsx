import { useDeferredValue, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Check, ChevronDown, ChevronRight, Clock3, PanelRight, SlidersHorizontal, ThumbsDown } from 'lucide-react'
import { enrollmentMethod, enrollmentNotice, passedCourseCodes } from '../academic'
import { catalogQuery, gradesQuery, scheduleQuery } from '../api'
import type { Course } from '../bindings/Course'
import type { Schedule } from '../bindings/Schedule'
import type { UserInfoResponse } from '../bindings/UserInfoResponse'
import { filterCatalog, searchTerms, toggleFilter, type Filters } from '../catalog'
import { marked, teachersOf } from '../marks'
import { MarkContext, useTeacherMarks } from '../useMarks'
import Reviews from './Reviews'
import { addOptions, cartOption, optionsIn, removeOptions, type CartOption, type EditPlan, type Plan } from '../planner'
import SemesterSelector, { type TermProps } from '../SemesterSelector'
import { Dialog, Empty, ErrorNotice, Loading, Refresh, SearchBox } from '../ui'
import { useSolver } from '../useSolver'
import { createMask } from '../utils/bitwise'
import { DAYS, formatCredits, formatSlot, periodRange } from '../utils/format'
import CourseOptions from './CourseOptions'
import { ActiveFilters, FilterPanel } from './Filters'
import Planner from './Planner'
import PlanToggle, { type PlanActions } from './Planner/PlanToggle'
import './catalog.css'

type Props = TermProps & { user: UserInfoResponse, plan: Plan, edit: EditPlan }
const noCourses: Course[] = []

function MeetingDays({ course }: { course: Course }) {
  const slots = course.classes.flatMap(s => [...s.slots, ...s.groups.flatMap(g => g.slots)])
  if (!slots.length) return <span className="muted no-times">时间待定</span>
  const byDay = Object.groupBy(slots, s => s.day)
  return <span className="meeting-days">
    {DAYS.map((day,i) => {
      const meetings = byDay[i+1] ?? []
      const times = Array.from(new Set(meetings.sort((a,b) => a.period[0] - b.period[0]).map(s => periodRange(s.period))))
      return <span key={day} title={Array.from(new Set(meetings.map(formatSlot))).join('\n')}>
        {times.length > 2 ? <b>{times.length} 段</b> : times.map(t => <b key={t}>{t}</b>)}
      </span>
    })}
  </span>
}

function EnrollmentTimes({ schedule }: { schedule: Schedule }) {
  const [open, setOpen] = useState(false)
  const active = enrollmentMethod(schedule.methods)
  const special = !active && schedule.methods.some(m => m.open)
  if (!schedule.methods.length) return <span className="muted">未开放</span>
  return <>
    <button className={'link time-status' + (active ? ' good-text' : '')} onClick={() => setOpen(true)} title={enrollmentNotice(schedule)}>
      <Clock3 />{active ? '开放中' : special ? '部分开放' : '未开放'}
    </button>
    {open && <Dialog title="选课时间" size="medium" onClose={() => setOpen(false)}>
      <dl className="facts">{schedule.methods.map(m => <div key={m.code}>
        <dt>{m.name}</dt><dd>{m.open && <span className="badge success">开放中</span>} {m.start?.slice(0,16) ?? '—'} 至 {m.end?.slice(0,16) ?? '—'}</dd>
      </div>)}</dl>
      {special && <footer><a className="btn" href="https://tis.sustech.edu.cn/" target="_blank" rel="noreferrer">前往 TIS</a></footer>}
    </Dialog>}
  </>
}

export default function Catalog(props: Props) {
  const [planning, setPlanning] = useState(false)
  return <CatalogTerm key={props.semester} {...props} planning={planning} setPlanning={setPlanning} />
}

function CatalogTerm({ user, plan, edit, planning, setPlanning, ...term }: Props & {
  planning: boolean, setPlanning: (value: boolean) => void
}) {
  const { semester } = term
  const list = useRef<HTMLDivElement>(null)
  const scroll = useRef(0)
  useLayoutEffect(() => {
    const el = list.current!
    el.scrollTop = scroll.current
    return () => { scroll.current = el.scrollTop }
  }, [])
  const [focus, setFocus] = useState<CartOption>()
  const [search, setSearch] = useState('')
  const keyword = useDeferredValue(search)
  const [filters, setFilters] = useState<Filters>({})
  const [filtering, setFiltering] = useState(false)
  const [review, setReview] = useState<string>()
  const marks = useTeacherMarks()
  const [openedId, setOpenedId] = useState<string>()
  const catalog = useQuery(catalogQuery(semester))
  const courses = catalog.data?.courses ?? noCourses
  const openedCourse = courses.find(c => c.id === openedId)
  const focusedCourse = focus && courses.find(c => c.code === focus.code && c.classes.some(s => s.groups.some(g => g.id === focus.id)))
  const schedule = useQuery(scheduleQuery(semester))
  const hidden = filters.hide ?? []
  const useGrades = hidden.includes('completed') || hidden.includes('missing') ||
    !!openedCourse?.dependencies?.length || !!focusedCourse?.dependencies?.length
  const transcript = useQuery({ ...gradesQuery(user.level), enabled: useGrades })
  const passed = useMemo(() => transcript.data && passedCourseCodes(transcript.data.grades), [transcript.data])
  const pinyin = useQuery({
    queryKey: ['pinyin'], staleTime: Infinity, enabled: searchTerms(keyword).some(t => /^[a-z]+$/.test(t)),
    queryFn: async () => (await import('../pinyin')).pinyinMatcher(),
  })
  const { cart, blocked, avoidSelected } = plan
  const planned = useMemo(() => optionsIn(cart), [cart])
  const selected = useMemo(() => schedule.data?.courses.flatMap(c => c.slots) ?? [], [schedule.data])
  const selectedMask = useMemo(() => createMask(selected), [selected])
  const unavailable = useMemo(() => avoidSelected ? [...blocked, ...selected] : blocked, [avoidSelected, selected, blocked])
  const blockedMask = useMemo(() => createMask(unavailable), [unavailable])
  const solver = useSolver(cart, unavailable, marks.index, !marks.loading && (!avoidSelected || !!schedule.data))
  const checkPlan = hidden.includes('conflict')
  const complete = checkPlan ? solver.complete : undefined
  const possible = checkPlan ? solver.possible : undefined
  const solutionMasks = useMemo(() => {
    if (!complete?.length) return
    const masks = new Map(Array.from(planned, ([id, o]) => [id, createMask(o.slots)]))
    return complete.map(ids => ids.reduce((mask, id) => mask | masks.get(id)!, 0n))
  }, [complete, planned])
  const { courses: found, unchecked } = useMemo(() => filterCatalog(courses, keyword, filters, {
    user, passed, selectedMask, planned, possible, solutionMasks, marks: marks.index, blocked: blockedMask, pinyin: pinyin.data,
  }), [courses, keyword, filters, user, passed, selectedMask, planned, possible, solutionMasks, marks.index, blockedMask, pinyin.data])
  const active = Object.values(filters).flat().length
  const [limit, setLimit] = useState(40)
  function resetList() {
    setOpenedId(undefined)
    setLimit(40)
    list.current?.scrollTo(0,0)
  }
  function apply(next: Filters) {
    setFilters(next)
    resetList()
  }
  const actions: PlanActions = {
    planned,
    toggle(options, remove) {
      if (remove) {
        edit({ cart: removeOptions(cart, options.map(o => o.id)) })
        return
      }
      edit({ cart: addOptions(cart, options) })
      if (!planned.size) setPlanning(true)
    },
  }
  const details = {
    semester, user, schedule: schedule.data, selectedMask, passed, actions,
    onReview: setReview,
  }

  return <MarkContext value={marks}>
    <h1 className="sr-only">选课</h1>
    <div className="catalog-tools">
      <div className="toolbar">
        <SemesterSelector {...term} />
        <Refresh busy={catalog.isFetching || schedule.isFetching} onClick={() => { void catalog.refetch(); void schedule.refetch() }} />
        {schedule.data && <EnrollmentTimes schedule={schedule.data} />}
        <SearchBox value={search} onChange={value => { setSearch(value); resetList() }} placeholder="课程名、课程号或教师" />
        <button className={'btn' + (active || filtering ? ' active' : '')}
          onClick={() => setFiltering(!filtering)} aria-expanded={filtering} aria-label={filtering ? '收起筛选' : '筛选'}>
          <SlidersHorizontal />筛选{active > 0 && <span>{active}</span>}
        </button>
        <button className={'btn' + (planning ? ' active' : '')} aria-label="排课" aria-expanded={planning}
          title={planning ? '收起排课' : '展开排课'} onClick={() => setPlanning(!planning)}>
          <PanelRight />排课{planned.size > 0 && !planning && <span>{planned.size}</span>}
        </button>
      </div>
      {filtering ? <FilterPanel courses={courses} filters={filters} update={apply} /> :
        active > 0 && <ActiveFilters filters={filters} update={apply} />}
    </div>
    <div className="selection-workspace">
      <div className="course-area">
        <div className="course-list" ref={list}>
          {found.length > 0 && <div className="course-grid course-head">
            <span className="course-name"><span>课程号</span><span>课程名称 <small>{found.length}</small></span></span>
            <span>教师</span>
            <span className="meeting-days">{DAYS.map((day,i) =>
              <button key={day} aria-label={'筛选' + day} title={'筛选' + day + '有课的班组'}
                aria-pressed={filters.day?.includes(String(i+1)) ?? false}
                onClick={() => apply(toggleFilter(filters,'day',String(i+1)))}>{day}</button>)}</span>
            <span>学分</span><span>班组</span><span>排课</span>
          </div>}
          <div className="stack">
            {marks.error && <ErrorNotice error={marks.error} retry={marks.retry} />}
            {catalog.isPending && <Loading label="正在获取全校课表" />}
            {catalog.isError && <ErrorNotice error={catalog.error} retry={catalog.refetch} />}
            {schedule.isError && <ErrorNotice error={schedule.error} retry={schedule.refetch} />}
            {useGrades && transcript.isError && <ErrorNotice error={transcript.error} retry={transcript.refetch} />}
            {pinyin.isError && <ErrorNotice error={pinyin.error} retry={pinyin.refetch} />}
            {checkPlan && !planning && solver.error && <ErrorNotice error={solver.error} />}
            {!!catalog.data?.omitted && <span className="muted">{catalog.data.omitted} 条教学班记录无法识别</span>}
            {!!unchecked && <span className="muted">{unchecked} 门先修待核对</span>}
            {checkPlan && solver.pending && <span className="muted">计算排课中</span>}
            {checkPlan && solver.result && !complete && <span className="muted">仅隐藏已确认冲突的班组</span>}
            {catalog.data && !found.length && <div className="panel">
              {courses.length ? <Empty title="没有匹配的课程">
                <button className="link" onClick={() => { setSearch(''); apply({}) }}>清除搜索和筛选</button>
              </Empty> : <Empty title="本学期暂无开课记录" />}
            </div>}
            {found.length > 0 && <div className="panel course-rows">
              {found.slice(0, limit).map(c => {
                const opened = openedCourse?.id === c.id
                const teachers = teachersOf(c)
                const skipped = teachers.filter(name => marked(marks.index, c.code, name))
                const badge = skipped.length > 0 && <ThumbsDown aria-label={'不想选 ' + skipped.join('、')} />
                const available = c.classes.flatMap(s => s.groups.map(g => cartOption(c, s, g)))
                const enrolled = schedule.data?.courses.some(row => row.code === c.code)
                return <article key={c.id} className={opened ? 'course opened' : 'course'}>
                  <div className="course-grid course-summary">
                    <button className="course-expand" aria-expanded={opened} aria-label={c.name + ' ' + c.code}
                      onClick={() => setOpenedId(opened ? undefined : c.id)}>
                      <span className="course-name">
                        <ChevronRight /><span className="course-code">{c.code}{badge}</span>
                        <span><strong>{c.name}</strong>{enrolled && <span className="enrolled-check" title="已选" aria-label="已选"><Check /></span>}</span>
                      </span>
                      <span className="teacher" title={teachers.map(t => skipped.includes(t) ? t + '（不想选）' : t).join('、')}>
                        <span>{teachers.slice(0,2).map((t,i) => <span key={t}>{i > 0 && '、'}<span className={skipped.includes(t) ? 'marked-name' : undefined}>{t}</span></span>)}
                          {teachers.length > 2 ? ' 等' : !teachers.length && '待定'}</span>
                        {badge}
                      </span>
                      <MeetingDays course={c} />
                      <span>{formatCredits(c.credits)}</span><span>{available.length}</span>
                    </button>
                    <PlanToggle scope="course" label={c.name} options={available} actions={actions} />
                  </div>
                  {opened && <CourseOptions course={c} {...details} />}
                </article>
              })}
              {found.length > limit && <button className="link more-courses" onClick={() => setLimit(limit + 40)}>更多课程<ChevronDown /></button>}
            </div>}
          </div>
        </div>
      </div>
      {planning && <Planner semester={semester} plan={plan} edit={edit} open={setFocus}
        solver={solver} mask={blockedMask} options={planned} />}
    </div>
    {focus && <Dialog title={focus.name} subtitle={focus.code} size="large" onClose={() => setFocus(undefined)}>
      {focusedCourse ? <CourseOptions course={focusedCourse} target={focus.id} {...details} />
        : <Empty title={catalog.isPending ? '正在获取教学班' : '本学期的课表中未找到该班组'} />}
    </Dialog>}
    {review && <Reviews code={review} close={() => setReview(undefined)} />}
  </MarkContext>
}
