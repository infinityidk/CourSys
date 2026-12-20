import assert from 'node:assert/strict'
import test from 'node:test'
import { formatSemester, isValidSemester, parseSemester, semesterCode, semesterOptions } from '../src/utils/format.ts'

test('any structurally valid consecutive academic year and term is accepted', () => {
  assert.equal(isValidSemester('2026-20271'), true)
  assert.equal(isValidSemester('2099-21003'), true)
  assert.deepEqual(parseSemester('2099-21003'), { startYear: 2099, endYear: 2100, term: 3 })
})

test('malformed, nonconsecutive, and out-of-domain semesters are rejected', () => {
  for (const semester of ['2026-2027', '2026/20271', '2026-20261', '2026-20274', '２０２６-20271']) {
    assert.equal(isValidSemester(semester), false, semester)
  }
})

test('calendar year and season select the right academic year across January', () => {
  for (const [year, season, expected] of [[2026,1,'2026-20271'], [2027,2,'2026-20272'], [2027,3,'2026-20273']] as const) {
    const term = semesterCode(year,season)
    assert.equal(term,expected)
    assert.ok(formatSemester(term).startsWith(year + ' '))
  }
  const options = semesterOptions('2026-20271','2024')
  assert.deepEqual(options.slice(0,5), ['2027-20281','2026-20273','2026-20272','2026-20271','2025-20263'])
  assert.equal(new Set(options).size, options.length)
  assert.ok(options.includes('2024-20251'))
  assert.ok(semesterOptions('2026-20271','2020').includes('2020-20211'))
})
