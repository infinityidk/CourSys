import type { Class } from './bindings/Class'
import type { Course } from './bindings/Course'
import type { Group } from './bindings/Group'
import type { Slot } from './bindings/Slot'
import { createMask, hasConflict, PERIODS, WEEKS } from './utils/bitwise.ts'
import { groupLabel } from './utils/format.ts'

export interface CartOption {
  id: string
  code: string
  name: string
  section: string
  classTeacher: string | null
  groupTeacher: string | null
  slots: Slot[]
  practiceFrom?: number
  credits: string
}
export type CartGroup = { id: string, name: string, target: number, options: CartOption[] }
export type Cart = Record<string, CartGroup>
export type Plan = { cart: Cart, blocked: Slot[], avoidSelected: boolean }
export type EditPlan = (change: Partial<Plan>) => void
export const emptyPlan: Plan = { cart: {}, blocked: [], avoidSelected: false }

export function cartOption(course: Course, section: Class, group: Group): CartOption {
  return {
    id: group.id,
    code: course.code,
    name: course.name,
    section: groupLabel(section.seq, group.seq),
    classTeacher: section.teacher,
    groupTeacher: group.teacher,
    slots: [...section.slots, ...group.slots],
    credits: course.credits,
    ...(group.seq !== '0' && { practiceFrom: section.slots.length }),
  }
}

export function optionsIn(cart: Cart) {
  return new Map(Object.values(cart).flatMap(group => group.options.map(o => [o.id, o] as const)))
}

export function distinctCourses(options: CartOption[]) {
  return new Set(options.map(o => o.code)).size
}

function unusedId(cart: Cart, code: string) {
  let id = code
  while (Object.hasOwn(cart, id)) id += '-'
  return id
}

const order = new Intl.Collator('zh-CN', { numeric: true })

export function addOptions(cart: Cart, options: CartOption[]): Cart {
  const known = optionsIn(cart)
  const additions = options.filter(o => {
    if (known.has(o.id)) return false
    known.set(o.id, o)
    return true
  })
  if (!additions.length) return cart
  const next = { ...cart }
  for (const [code, items] of Map.groupBy(additions, o => o.code)) {
    const existing = Object.values(next).find(g => g.options.some(o => o.code === code))
    const group = existing ?? { id: unusedId(next, code), name: items[0].name, target: 1, options: [] }
    const byCourse = Map.groupBy([...group.options, ...items], o => o.code)
    byCourse.get(code)!.sort((a,b) => order.compare(a.section, b.section))
    next[group.id] = { ...group, options: Array.from(byCourse.values()).flat() }
  }
  return next
}

export function removeOptions(cart: Cart, ids: string[]): Cart {
  const removing = new Set(ids)
  const next = { ...cart }
  for (const group of Object.values(cart)) {
    const options = group.options.filter(o => !removing.has(o.id))
    if (options.length === group.options.length) continue
    if (!options.length) delete next[group.id]
    else next[group.id] = { ...group, options, target: Math.min(group.target, distinctCourses(options)) }
  }
  return next
}

export function mergeGroups(cart: Cart, id: string, name: string, others: string[]) {
  const base = cart[id]
  const next = { ...cart }
  const options = [...base.options]
  for (const key of new Set(others)) {
    if (key === id || !Object.hasOwn(next, key)) continue
    options.push(...next[key].options)
    delete next[key]
  }
  next[id] = { ...base, name, options }
  return next
}

export function splitGroup(cart: Cart, id: string) {
  const { options } = cart[id]
  const next = { ...cart }
  delete next[id]
  for (const [code, list] of Map.groupBy(options, o => o.code)) {
    const key = unusedId(next, code)
    next[key] = { id: key, name: list[0].name, target: 1, options: list }
  }
  return next
}

export function toggleTime(blocked: Slot[], day: number, period: number): Slot[] {
  const other = blocked.filter(s => s.day !== day || s.period[0] !== period)
  if (other.length !== blocked.length) return other
  return [...blocked, { day, period: [period, period], room: '', weeks: Array.from({ length: WEEKS }, (_, i) => i + 1) }]
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function inRange(value: unknown, max: number): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value > 0 && value <= max
}

function slots(value: unknown): value is Slot[] {
  return Array.isArray(value) && value.every(s => record(s) && inRange(s.day, 7) &&
    typeof s.room === 'string' && Array.isArray(s.period) && s.period.length === 2 &&
    s.period.every(p => inRange(p, PERIODS)) && s.period[0] <= s.period[1] &&
    Array.isArray(s.weeks) && s.weeks.length > 0 && s.weeks.every((w: unknown,i: number,all: number[]) =>
      inRange(w, WEEKS) && (i === 0 || w > all[i - 1])))
}

function option(value: unknown): value is CartOption {
  return record(value) && typeof value.id === 'string' && Boolean(value.id) &&
    typeof value.code === 'string' && Boolean(value.code) && typeof value.name === 'string' &&
    typeof value.section === 'string' && Boolean(value.section) &&
    typeof value.credits === 'string' && Number.isFinite(Number(value.credits)) && Number(value.credits) >= 0 &&
    [value.classTeacher, value.groupTeacher].every(t => t === null || typeof t === 'string') &&
    slots(value.slots) &&
    (value.practiceFrom === undefined || value.practiceFrom === 0 || inRange(value.practiceFrom, value.slots.length))
}

export function readPlan(value: unknown, semester: string): Plan {
  const invalid = new Error('排课文件格式有误，请选择 CourSys 导出的 JSON 文件')
  if (!record(value) || value.version !== 2 || typeof value.avoidSelected !== 'boolean') throw invalid
  if (value.semester !== semester) throw new Error('文件属于其他学期，请先切换到对应学期')
  const { cart, blocked, avoidSelected } = value
  if (!record(cart) || !slots(blocked) || blocked.some(s => s.period[0] !== s.period[1] || s.weeks.length !== WEEKS) ||
    new Set(blocked.map(s => s.day * PERIODS + s.period[0])).size !== blocked.length) throw invalid
  const ids = new Set<string>()
  const groups: Cart = {}
  for (const [id, group] of Object.entries(cart)) {
    if (!id || Object.hasOwn(Object.prototype, id) || !record(group) || group.id !== id ||
      typeof group.name !== 'string' || !Array.isArray(group.options) || !group.options.every(option) ||
      !inRange(group.target, distinctCourses(group.options))) throw invalid
    for (const opt of group.options) {
      if (ids.has(opt.id)) throw new Error('同一教学班出现在多个课程组，请检查排课文件')
      ids.add(opt.id)
    }
    groups[id] = { id, name: group.name, target: group.target, options: group.options }
  }
  return { cart: groups, blocked, avoidSelected }
}

// Admit only sections resolved from the current semester's catalog. Keep
// the model out of the trusted course data and the editable draft.
export function previewOptions(ids: string[], courses: Course[], existing: { code: string, slots: Slot[] }[]) {
  const wanted = new Set(ids)
  if (!ids.length || wanted.size !== ids.length) return
  const found = new Map<string, CartOption>()
  const codes = new Set(existing.map(c => c.code))
  let used = createMask(existing.flatMap(c => c.slots))
  for (const course of courses) for (const section of course.classes) for (const group of section.groups) {
    if (!wanted.has(group.id)) continue
    if (found.has(group.id) || section.restricted || codes.has(course.code)) return
    const option = cartOption(course, section, group)
    const mask = createMask(option.slots)
    if (!mask || hasConflict(mask, used)) return
    used |= mask
    codes.add(course.code)
    found.set(group.id, option)
  }
  if (ids.length === found.size) return ids.map(id => found.get(id)!)
}
