import type { EnrollmentCounts } from './bindings/EnrollmentCounts'
import type { Schedule } from './bindings/Schedule'
import type { Dependency } from './bindings/Dependency'

export function numeric(value: string | null) {
  if (!value?.trim()) return null
  const n = Number(value)
  return Number.isFinite(n) && n >= 0 ? n : null
}

export function capacity(counts: EnrollmentCounts, level: string) {
  const category = level === '2' ? 'graduate' : 'undergraduate'
  const limit = numeric(counts[`${category}_capacity`])
  const used = numeric(counts[`${category}_capacity_number`])
  const actual = numeric(counts[`${category}_number`])
  const full = limit !== null && used !== null && used >= limit
  return { limit, used, actual, full }
}

export function scheduleTotals(schedule: Schedule, visible = schedule.courses) {
  const used = schedule.courses.reduce((sum, c) => sum + (numeric(c.coin) ?? 0), 0)
  const credits = visible.reduce((sum, c) => sum + (numeric(c.credits) ?? 0), 0)
  const remaining = schedule.total_coin == null ? null : schedule.total_coin - used
  return { credits, used, remaining }
}

export function coinValid(value: string, available: number) {
  return /^\d+$/.test(value) && Number.isSafeInteger(Number(value)) && Number(value) <= available
}

export function prerequisiteStatus(deps: Dependency[][] | null, passed: Set<string> | undefined) {
  if (!deps) return 'unknown'
  if (!deps.length) return 'none'
  if (!passed) return 'unknown'
  return deps.every(group => group.some(d => passed.has(d.code))) ? 'met' : 'missing'
}

// TIS lists several overlapping channels. Use the usual general channel
// without ever guessing a retake or trying another submission after a refusal.
export function enrollmentMethod(methods: Schedule['methods']) {
  const open = methods.filter(m => m.open).map(m => m.code)
  const general = ['bxxk', 'xxxk'].find(code => open.includes(code))
  if (general) return general
  const regular = open.filter(code => code === 'kzyxk' || code === 'zynknjxk')
  return regular.length === 1 ? regular[0] : undefined
}

export function enrollmentNotice(schedule: Schedule) {
  if (!schedule.methods.length) return 'TIS 暂未提供本学期的选课配置'
  if (schedule.methods.some(m => m.open)) return ''
  const end = schedule.methods.map(m => m.end).filter(Boolean).sort().at(-1)
  return '当前未开放选课' + (end ? '，选课截止于 ' + end.slice(0,16) : '')
}
