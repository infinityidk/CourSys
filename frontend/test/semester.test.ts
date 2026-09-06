import assert from 'node:assert/strict'
import test from 'node:test'
import { isValidSemester, parseSemester } from '../src/utils/format.ts'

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
