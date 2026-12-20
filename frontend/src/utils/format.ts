import type { Slot } from '../bindings/Slot'

export const DAYS = ['周一', '周二', '周三', '周四', '周五', '周六', '周日']
export const TIMES = [
  ['08:00', '08:50'], ['09:00', '09:50'], ['10:20', '11:10'], ['11:20', '12:10'],
  ['14:00', '14:50'], ['15:00', '15:50'], ['16:20', '17:10'], ['17:20', '18:10'],
  ['19:00', '19:50'], ['20:00', '20:50'], ['21:00', '21:50'],
]

export function periodRange([start, end]: Slot['period']) {
  return start === end ? String(start) : start + '–' + end
}

export function periodLabel(period: Slot['period']) {
  return periodRange(period) + ' 节'
}

export function slotTime([start, end]: Slot['period']) {
  return TIMES[start - 1][0] + '–' + TIMES[end - 1][1]
}

export function groupLabel(section: string, group: string | null) {
  return section + ' 班' + (group && group !== '0' ? ' ' + group + ' 组' : '')
}

export function levelName(level: string) {
  return level === '1' ? '本科生' : level === '2' ? '研究生' : '学生'
}

export function formatCredits(value: string) {
  const text = value.trim()
  return text && Number.isFinite(Number(text)) ? String(Number(text)) : text
}

const eras: Record<string, string> = {
  1: '大一', 2: '大二', 3: '大三', 4: '大四', 5: '大五', G: '研究生', O: '其他',
}
const terms = ['', '秋季学期', '春季学期', '夏季学期']

export function formatEra(code: string) {
  return eras[code] ?? '未知'
}

export function formatWeeks(weeks: number[]) {
  if (!weeks.length) return ''
  if (weeks.length >= 3 && weeks.every((v, i) => !i || v === weeks[i - 1] + 2)) {
    return weeks[0] + '–' + weeks.at(-1) + (weeks[0] % 2 ? '单周' : '双周')
  }
  const ranges: string[] = []
  for (let i = 0; i < weeks.length; i++) {
    const start = weeks[i]
    while (weeks[i + 1] === weeks[i] + 1) i++
    ranges.push(weeks[i] === start ? String(start) : start + '–' + weeks[i])
  }
  return ranges.join(',') + '周'
}

export function formatSlot(s: Slot) {
  return [DAYS[s.day - 1], periodLabel(s.period), formatWeeks(s.weeks), s.room].filter(Boolean).join('  ')
}

export function isValidSemester(code: string) {
  return /^\d{4}-\d{4}[1-3]$/.test(code) && Number(code.slice(5,9)) === Number(code.slice(0,4)) + 1
}

export function parseSemester(code: string) {
  if (!isValidSemester(code)) throw new Error('学期格式有误')
  return { startYear: Number(code.slice(0,4)), endYear: Number(code.slice(5,9)), term: Number(code[9]) }
}

export function formatSemester(code: string) {
  if (!isValidSemester(code)) return code || '未知学期'
  const { startYear, endYear, term } = parseSemester(code)
  return (term === 1 ? startYear : endYear) + ' ' + terms[term]
}

export function semesterCode(year: number, season: number) {
  const start = season === 1 ? year : year - 1
  return String(start).padStart(4, '0') + '-' + String(start + 1).padStart(4, '0') + season
}

export function semesterOptions(current: string, grade: string | null) {
  if (!isValidSemester(current)) return []
  const { startYear, term } = parseSemester(current)
  const years = startYear - Number(grade)
  const past = years >= 0 && years < 10 && Number.isInteger(years) ? Math.max(10, 3 * (years + 1)) : 10
  return Array.from({ length: past + 3 }, (_, i) => {
    const index = startYear * 3 + term - 1 + 3 - i
    const first = Math.floor(index / 3)
    const season = index % 3 + 1
    return semesterCode(season === 1 ? first : first + 1, season)
  }).filter(isValidSemester)
}
