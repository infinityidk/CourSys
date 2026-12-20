import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { ArrowDown, ArrowUp, ChevronRight } from 'lucide-react'
import { gradesQuery } from '../api'
import { numeric } from '../academic'
import type { GradeResponse } from '../bindings/GradeResponse'
import type { GradesResponse } from '../bindings/GradesResponse'
import { Dialog, Empty, ErrorNotice, Loading, Refresh, SearchBox } from '../ui'
import { formatSemester } from '../utils/format'
import './grades.css'

const gpa = (value: number | null) => value?.toFixed(2) ?? '—'
const termName = (code: string) => formatSemester(code).replace('学期', '').replaceAll(' ', '')
const rank = (g: GradeResponse) => g.ranking ? g.ranking + (g.students ? ' / ' + g.students : '') : '—'

function Trend({ data, selected, select }: {
  data: GradesResponse, selected: string, select: (term: string) => void
}) {
  const terms = new Map(data.grades.map(g => [termName(g.semester), g.semester]))
  const order = (term: string) => Number(term.slice(0,4)) * 3 + '春夏秋'.indexOf(term[4])
  const points = data.years.flatMap(y => y.seasons)
    .sort((a, b) => order(a.season_name) - order(b.season_name))
  const values = points.flatMap(p => p.season_gpa ?? [])
  if (!values.length) return null
  const min = Math.min(...values)
  const span = Math.max(.25, Math.max(...values) - min)
  const x = (i: number) => (i + .5) * 100 / points.length
  const y = (n: number) => 67 - (n - min) / span * 40
  return <div className="trend-scroll">
    <div className="grade-trend" style={{ minWidth: points.length * 80 }} role="group" aria-label="各学期绩点">
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        {points.map(({ season_gpa: v }, i) => {
          const prev = points[i - 1]?.season_gpa
          return v != null && prev != null &&
            <line key={i} x1={x(i - 1)} y1={y(prev)} x2={x(i)} y2={y(v)} vectorEffect="non-scaling-stroke" />
        })}
      </svg>
      {points.map(({ season_name: name, season_gpa: value }, i) => {
        const term = terms.get(name)
        return <button key={i} disabled={!term} aria-pressed={term === selected} onClick={() => select(term === selected ? '' : term!)}>
          <span style={{top: (value == null ? 47 : y(value)) + '%'}}>{gpa(value)}{value != null && <i />}</span>
          <small>{name}</small>
        </button>
      })}
    </div>
  </div>
}

function Summary({ data, selected, select }: {
  data: GradesResponse, selected: string, select: (term: string) => void
}) {
  const [open, setOpen] = useState(false)
  if (!data.summary_available) return <p className="muted">绩点暂不可用</p>
  if (data.gpa == null && !data.ranking && !data.years.length) return null
  return <div className="panel grade-summary">
    <div className="grade-key">
      <dl>
        <div><dt>平均绩点</dt><dd>{gpa(data.gpa)}</dd></div>
        <div><dt>排名</dt><dd>{data.ranking || '—'}</dd></div>
      </dl>
      {data.years.length > 0 && <button className="link" onClick={() => setOpen(true)}>历年绩点<ChevronRight /></button>}
    </div>
    <Trend data={data} selected={selected} select={select} />
    {open && <Dialog title="历年绩点" size="medium" onClose={() => setOpen(false)}>
      <table className="year-table">
        <thead><tr><th>学年</th><th>秋季</th><th>春季</th><th>夏季</th><th>学年绩点</th></tr></thead>
        <tbody>{data.years.map(y => <tr key={y.year}>
          <th>{y.year}</th>
          {['秋','春','夏'].map(s => <td key={s}>{gpa(y.seasons.find(t => t.season_name.includes(s))?.season_gpa ?? null)}</td>)}
          <td><strong>{gpa(y.year_gpa)}</strong></td>
        </tr>)}</tbody>
      </table>
    </Dialog>}
  </div>
}

function GradeDetails({ grade: g, onClose }: { grade: GradeResponse, onClose: () => void }) {
  return <Dialog title={g.name} onClose={onClose}>
    <p className="course-meta"><span>{g.code}</span><span>{formatSemester(g.semester)}</span></p>
    <dl className="facts">
      {[['开课院系', g.department], ['类别', g.category], ['性质', g.nature], ['学分', g.credits],
        ['等级', g.grade], ['分数', g.score], ['班级排名', g.ranking], ['修读人数', g.students]].map(([name, value]) =>
        <div key={name}><dt>{name}</dt><dd>{value ?? '—'}</dd></div>)}
    </dl>
  </Dialog>
}

type SortKey = 'semester' | 'credits' | 'score' | 'ranking'
const sortLabels = { semester: '学期', credits: '学分', score: '分数', ranking: '班级排名' }

function Transcript({ data, refresh }: { data: GradesResponse, refresh: React.ReactNode }) {
  const [search, setSearch] = useState('')
  const [term, setTerm] = useState('')
  const [sort, setSort] = useState<{ key: SortKey, asc: boolean }>({ key: 'semester', asc: false })
  const [detail, setDetail] = useState<GradeResponse>()
  const semesters = Array.from(new Set(data.grades.map(g => g.semester))).sort().reverse()
  const selected = semesters.includes(term) ? term : ''
  const keyword = search.trim().toLowerCase()
  const rows = data.grades.filter(g => (!selected || g.semester === selected) &&
    (g.name + ' ' + g.code).toLowerCase().includes(keyword)).sort((a,b) => {
      const { key, asc } = sort
      const direction = asc ? 1 : -1
      if (key === 'semester') return direction * a.semester.localeCompare(b.semester)
      const x = numeric(String(a[key] ?? ''))
      const y = numeric(String(b[key] ?? ''))
      if (x == null || y == null) return Number(x == null) - Number(y == null)
      return direction * (x-y)
    })
  function header(key: SortKey) {
    const selected = sort.key === key
    return <button onClick={() => setSort({key, asc: selected ? !sort.asc : key === 'ranking'})}
      aria-label={sortLabels[key] + '排序'} title={'按' + sortLabels[key] + '排序'}>
      {sortLabels[key]}{selected && (sort.asc ? <ArrowUp /> : <ArrowDown />)}
    </button>
  }
  return <>
    <Summary data={data} selected={selected} select={setTerm} />
    {data.grades.length === 0 ? <Empty title="暂无成绩">{refresh}</Empty> : <>
      <div className="toolbar grade-filters">
        <select aria-label="成绩学期" value={selected} onChange={e => setTerm(e.target.value)}>
          <option value="">全部学期</option>
          {semesters.map(s => <option key={s} value={s}>{formatSemester(s)}</option>)}
        </select>
        <SearchBox placeholder="课程名或课程号" value={search} onChange={setSearch} />
        <span className="muted push">{rows.length} 门课</span>{refresh}
      </div>
      {!rows.length ? <Empty title="没有匹配的课程" /> : <div className="panel grade-list">
        <div className="grade-row grade-head">
          <span>课程号</span><span>课程名称</span>{header('semester')}{header('credits')}{header('score')}<span>等级</span>{header('ranking')}
        </div>
        {rows.map((g,i) => {
          const score = numeric(g.score)
          return <button key={i} className="grade-row" onClick={() => setDetail(g)}>
            <span className="grade-code">{g.code}</span><span>{g.name}</span>
            <span>{termName(g.semester)}</span><span>{g.credits}</span>
            <span className="grade-score">{g.score || '—'}
              {score != null && score <= 100 && <span className="bar"><i style={{width: score + '%'}} /></span>}
            </span>
            <strong className={g.grade === 'F' ? 'error-text' : ''}>{g.grade || '—'}</strong>
            <span>{rank(g)}</span><ChevronRight />
          </button>
        })}
      </div>}
      {detail && <GradeDetails grade={detail} onClose={() => setDetail(undefined)} />}
    </>}
  </>
}

export default function Grades({level}: {level: string}) {
  const query = useQuery(gradesQuery(level))
  return <div className="stack">
    <h1 className="sr-only">成绩单</h1>
    {query.isPending && <Loading label="正在获取成绩" />}
    {query.isError && <ErrorNotice error={query.error} retry={query.refetch} />}
    {query.data && <Transcript data={query.data} refresh={<Refresh busy={query.isFetching} onClick={query.refetch} />} />}
  </div>
}
