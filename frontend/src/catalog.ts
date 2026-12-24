import type { Course } from './bindings/Course'
import type { UserInfoResponse } from './bindings/UserInfoResponse'
import { marked, type Marks } from './marks.ts'
import { capacity, forbidden, prerequisiteStatus } from './academic.ts'
import { createMask, hasConflict } from './utils/bitwise.ts'
import { DAYS, formatCredits, formatEra } from './utils/format.ts'

const hideOptions = {
  full: '已满班组', denied: '不符合选课限制', selected: '与已选课程冲突',
  marked: '不想选', conflict: '与排课方案冲突', completed: '已修课程', missing: '未满足先修要求',
}
export const facets = {
  day: '星期', period: '节次', category: '类别', nature: '性质',
  era: '年级', credits: '学分', department: '院系', hide: '隐藏',
}
export type Facet = keyof typeof facets
export type Filters = Partial<Record<Facet, string[]>>
const periods = [[1,2],[3,4],[5,6],[7,8],[9,10],[11,11]]

export function facetLabel(key: Facet, id: string) {
  if (key === 'era') return formatEra(id)
  if (key === 'day') return DAYS[Number(id) - 1]
  if (key === 'period') {
    const [a,b] = periods[Number(id)]
    return (a === b ? a : a + '–' + b) + ' 节'
  }
  if (key === 'credits') return id + ' 学分'
  if (key === 'hide') return hideOptions[id as keyof typeof hideOptions]
  return id
}

export function filterChoices(courses: Course[]): Record<Facet, string[]> {
  const unique = (values: string[]) => Array.from(new Set(values.filter(Boolean))).sort((a,b) => a.localeCompare(b, 'zh-CN', {numeric: true}))
  return {
    day: DAYS.map((_, i) => String(i + 1)), period: periods.map((_, i) => String(i)),
    department: unique(courses.flatMap(c => c.classes.map(s => s.department))),
    nature: unique(courses.map(c => c.nature ?? '')),
    category: unique(courses.map(c => c.category)),
    era: unique(courses.map(c => c.era)),
    credits: unique(courses.map(c => formatCredits(c.credits))).sort((a,b) => Number(a) - Number(b)),
    hide: Object.keys(hideOptions),
  }
}

export function toggleFilter(filters: Filters, key: Facet, id: string): Filters {
  const values = filters[key] ?? []
  return { ...filters, [key]: values.includes(id) ? values.filter(value => value !== id) : [...values, id] }
}

export type MatchPinyin = (text: string, query: string) => boolean

export type SearchContext = {
  user: UserInfoResponse
  passed?: Set<string>
  selectedMask?: bigint
  blocked?: bigint
  planned?: ReadonlyMap<string, unknown>
  possible?: Set<string>
  solutionMasks?: bigint[]
  pinyin?: MatchPinyin
  marks?: Marks
}

export function searchTerms(query: string) {
  return query.normalize('NFKC').toLowerCase().trim().split(/\s+/).filter(Boolean)
}

export function filterCatalog(courses: Course[], search: string, filters: Filters, context: SearchContext) {
  const { user, passed, selectedMask, blocked = 0n, planned, possible, solutionMasks, pinyin } = context
  const terms = searchTerms(search)
  const hide = new Set(filters.hide)
  const matches = (word: string, value: string | null) => value &&
    (value.normalize('NFKC').toLowerCase().includes(word) || pinyin?.(value, word))
  const include = (key: Facet, value: string | null) => !filters[key]?.length || filters[key].includes(value ?? '')
  const time = Boolean(filters.day?.length || filters.period?.length)
  const ranges = filters.period?.map(i => periods[Number(i)])
  const found: Course[] = []
  let unchecked = 0
  for (const c of courses) {
    if (!include('category', c.category) || !include('nature', c.nature) || !include('era', c.era)) continue
    if (filters.credits?.length && !filters.credits.includes(formatCredits(c.credits))) continue
    if (hide.has('completed') && passed?.has(c.code)) continue
    const status = hide.has('missing') && prerequisiteStatus(c.dependencies, passed)
    if (status === 'missing') continue
    const rest = terms.filter(t => !matches(t, c.code) && !matches(t, c.name))
    const classes: Course['classes'] = []
    for (const s of c.classes) {
      if (!include('department', s.department)) continue
      if (hide.has('denied') && forbidden(s.allowed, s.denied, user)) continue
      const groupTerms = rest.filter(t => !matches(t, s.teacher) && !matches(t, s.note))
      const groups = s.groups.filter(g => {
        if (!groupTerms.every(t => matches(t, g.teacher))) return false
        if (hide.has('marked') && marked(context.marks, c.code, s.teacher, g.teacher)) return false
        if (hide.has('full') && capacity(g.counts, user.level).full) return false
        if (!time && !hide.has('selected') && !hide.has('conflict')) return true
        const slots = [...s.slots, ...g.slots]
        if (time && !slots.some(({day, period: [a,b]}) => include('day', String(day)) &&
          (!ranges?.length || ranges.some(([start,end]) => a <= end && b >= start)))) return false
        if (!hide.has('selected') && !hide.has('conflict')) return true
        const mask = createMask(slots)
        if (hide.has('selected') && selectedMask && hasConflict(mask, selectedMask)) return false
        if (!hide.has('conflict')) return true
        if (hasConflict(mask, blocked)) return false
        if (!solutionMasks?.length) return true
        if (planned?.has(g.id)) return possible?.has(g.id) ?? true
        return solutionMasks.some(solution => !hasConflict(solution, mask))
      })
      if (groups.length) classes.push(groups.length === s.groups.length ? s : { ...s, groups })
    }
    if (classes.length) {
      if (status === 'unknown') unchecked++
      found.push({ ...c, classes })
    }
  }
  return { courses: found, unchecked }
}
