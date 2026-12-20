import type { EnrollmentCounts } from './bindings/EnrollmentCounts'
import type { GradeResponse } from './bindings/GradeResponse'
import type { Schedule } from './bindings/Schedule'
import type { UserInfoResponse } from './bindings/UserInfoResponse'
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

export function passedCourseCodes(grades: Pick<GradeResponse, 'code' | 'grade'>[]) {
  return new Set(grades.filter(g => /^(?:[ABCD][+-]?|P|PASS|合格|通过|免修|优秀|良好|中等|及格)$/i
    .test(g.grade?.trim() ?? '')).map(g => g.code))
}

export function prerequisiteStatus(deps: Dependency[][] | null, passed: Set<string> | undefined) {
  if (!deps) return 'unknown'
  if (!deps.length) return 'none'
  if (!passed) return 'unknown'
  return deps.every(group => group.some(d => passed.has(d.code))) ? 'met' : 'missing'
}

const fields: Record<string, keyof UserInfoResponse> = {
  层次: 'level', 年级: 'grade', 学院: 'department', 专业: 'major',
  grade: 'grade', department: 'department', major: 'major', level: 'level',
}

// A comma joins alternatives, a semicolon joins conditions. Missing profile
// fields are unknown and should not make courses disappear from search.
function matchRule(rule: string, user: UserInfoResponse): boolean | undefined {
  const tests = rule.split(/[;；]/).filter(s => s.trim()).map(pair => {
    const [field, value] = pair.split(/[:：]/).map(s => s.trim())
    const key = fields[field]
    const actual = user[key]
    if (!value || !actual) return undefined
    if (key === 'level') {
      if (/^本科生?$/.test(value)) return actual === '1'
      if (/^研究生$/.test(value)) return actual === '2'
      if (/^(硕士|博士)生?$/.test(value)) return actual === '1' ? false : undefined
    }
    return actual === value
  })
  if (tests.includes(false)) return false
  if (!tests.length || tests.includes(undefined)) return undefined
  return true
}

export function forbidden(allowed: string | null, denied: string | null, user: UserInfoResponse) {
  const matches = (text: string | null) => (text ?? '').split(/[,，]/).filter(s => s.trim()).map(s => matchRule(s, user))
  const inclusions = matches(allowed)
  return matches(denied).includes(true) || (inclusions.length > 0 && inclusions.every(v => v === false))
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
