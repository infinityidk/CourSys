import { useState } from 'react'
import { Dialog } from './ui'
import { formatSemester, parseSemester, semesterCode } from './utils/format'

export interface TermProps {
  semester: string
  semesters: string[]
  onSemester: (s: string) => void
}

export default function SemesterSelector({ semester, semesters, onSemester }: TermProps) {
  const [custom, setCustom] = useState(false)
  const options = semesters.includes(semester) ? semesters : [semester, ...semesters]
  const { startYear, endYear, term } = parseSemester(semester)
  return <>
    <select className="term-picker" aria-label="选择学期" value={semester} onChange={e => {
      if (e.target.value === 'custom') setCustom(true)
      else onSemester(e.target.value)
    }}>
      {options.map(s => <option key={s} value={s}>{formatSemester(s).replace('学期','')}</option>)}
      <option value="custom">其他学期…</option>
    </select>
    {custom && <Dialog title="其他学期" hasCancel onClose={() => setCustom(false)}>
      <form className="stack" onSubmit={e => {
        e.preventDefault()
        const fields = new FormData(e.currentTarget)
        onSemester(semesterCode(Number(fields.get('year')), Number(fields.get('season'))))
        setCustom(false)
      }}>
        <div className="row term-custom">
          <label>年份<input type="number" name="year" required autoFocus min={1001} max={9998}
            defaultValue={term === 1 ? startYear : endYear} /></label>
          <label>学期<select name="season" defaultValue={term}>
            <option value="2">春季</option><option value="3">夏季</option><option value="1">秋季</option>
          </select></label>
        </div>
        <footer><button type="button" className="btn" onClick={() => setCustom(false)}>取消</button>
          <button className="btn primary">切换学期</button></footer>
      </form>
    </Dialog>}
  </>
}
