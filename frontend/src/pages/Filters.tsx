import { useMemo, useState } from 'react'
import { Check, X } from 'lucide-react'
import type { Course } from '../bindings/Course'
import { facets, facetLabel, filterChoices, toggleFilter, type Facet, type Filters } from '../catalog'
import { MarkList } from './TeacherMarks'
import { SearchBox } from '../ui'

const fields: Facet[] = ['day','period','category','nature','era','credits','hide','department']
type Props = { filters: Filters, update: (value: Filters) => void }

export function FilterPanel({ courses, filters, update }: Props & { courses: Course[] }) {
  const [search, setSearch] = useState('')
  const options = useMemo(() => filterChoices(courses), [courses])
  return <section className="filter-panel" aria-label="筛选课程">
    <div className="filter-choices">
      {fields.map(key => options[key].length > 0 && <div key={key} className={'filter-field field-' + key}>
        <strong>{facets[key]}</strong>
        <div className="row">
          {key === 'department' && options.department.length > 12 &&
            <SearchBox value={search} onChange={setSearch} placeholder="查找院系" />}
          {options[key].filter(id => key !== 'department' || id.includes(search.trim()) || filters[key]?.includes(id)).map(id => {
            const checked = filters[key]?.includes(id) ?? false
            return <button className="chip" aria-pressed={checked} key={id}
              onClick={() => update(toggleFilter(filters, key, id))}>
              {key === 'hide' && <span>{checked && <Check />}</span>}{facetLabel(key,id)}
            </button>
          })}
          {key === 'hide' && <MarkList />}
        </div>
      </div>)}
    </div>
    <button className="link" disabled={!Object.values(filters).some(f => f.length)} onClick={() => update({})}>清除筛选</button>
  </section>
}

export function ActiveFilters({ filters, update }: Props) {
  return <div className="row active-filters">
    {(Object.keys(filters) as Facet[]).flatMap(key => filters[key]?.map(id =>
      <button className="chip" key={key + id} onClick={() => update(toggleFilter(filters,key,id))}>
        {key === 'hide' && '隐藏'}{facetLabel(key, id)}<X />
      </button>))}
    <button className="link" onClick={() => update({})}>清除筛选</button>
  </div>
}
