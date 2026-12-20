import assert from 'node:assert/strict'
import test from 'node:test'
import {
  capacity, coinValid, enrollmentMethod, forbidden, numeric, passedCourseCodes,
  prerequisiteStatus, scheduleTotals,
} from '../src/academic.ts'
import { courses, exampleSchedule } from './fixtures.mjs'

const user = { level: '1', grade: '2024', department: '数学系', major: '数学与应用数学' }
const counts = courses[0].classes[0].groups[0].counts

test('capacity uses the counted headcount even when actual enrollment exceeds the cap', () => {
  const raw = { ...counts, undergraduate_number: '46' }
  assert.deepEqual(capacity(raw, '1'), { used: 34, limit: 40, actual: 46, full: false })
  assert.deepEqual(capacity(raw, '2'), { used: 3, limit: 10, actual: 3, full: false })
  assert.equal(capacity({ ...raw, undergraduate_capacity_number: '40' }, '1').full, true)
  assert.equal(capacity({ ...raw, undergraduate_capacity: null }, '1').full, false)
  assert.equal(capacity({ ...raw, undergraduate_capacity_number: null }, '1').full, false)
})

test('coin inputs, empty budgets and missing values stay distinct', () => {
  for (const v of [null,'','  ','-1','bad','Infinity']) assert.equal(numeric(v), null)
  for (const v of ['-1','+1','1.5','1e1','', '11']) assert.equal(coinValid(v,10),false)
  for (const v of ['0','10']) assert.equal(coinValid(v,10),true)
  const schedule = exampleSchedule()
  assert.deepEqual(scheduleTotals(schedule), { credits:21, used:75, remaining:75 })
  assert.equal(scheduleTotals({ ...schedule, total_coin: null }).remaining, null)
  assert.deepEqual(scheduleTotals(schedule,schedule.courses.slice(0,1)), { credits:4, used:75, remaining:75 })
})

test('auto selection prefers open general channels independently of order', () => {
  const method = (code: string, open = true) => ({ code, name: code, open, start: null, end: null })
  assert.equal(enrollmentMethod(['cxxk','xxxk','kzyxk','bxxk'].map(c => method(c))), 'bxxk')
  assert.equal(enrollmentMethod([method('bxxk',false),method('xxxk')]), 'xxxk')
  assert.equal(enrollmentMethod([method('kzyxk')]), 'kzyxk')
  assert.equal(enrollmentMethod([method('cxxk')]), undefined)
  assert.equal(enrollmentMethod([method('bxxk',false)]), undefined)
  assert.equal(enrollmentMethod([]), undefined)
})

test('restrictions join fields with AND and groups with OR while retaining uncertain matches', () => {
  assert.equal(forbidden('年级:2026;学院:数学系;,年级:2024;专业:数学与应用数学;',null,user),false)
  assert.equal(forbidden('年级:2026;学院:数学系;，层次：硕士；',null,user),true)
  assert.equal(forbidden(null,'年级:2024;学院:数学系;',user),true)
  assert.equal(forbidden(null,'年级:2024;学院:未知院系;',user),false)
  assert.equal(forbidden('年级:2024;书院:测试书院;',null,user),false)
  assert.equal(forbidden('专业:计算机;',null,{ ...user, major: null }),false)
  assert.equal(forbidden('层次:博士;',null,{ ...user, level: '2' }),false)
})

test('unverified prerequisites, absent grades and disjunctive clauses are not interchangeable', () => {
  const passed = passedCourseCodes(['A','P','F','不及格',null,'通过','NP'].map((grade,i) => ({code:'CS'+i,grade})))
  assert.deepEqual([...passed],['CS0','CS1','CS5'])
  const deps = [[{code:'CS0',name:'A'},{code:'CS2',name:'B'}],[{code:'CS1',name:'C'}]]
  assert.equal(prerequisiteStatus(deps,passed),'met')
  assert.equal(prerequisiteStatus(deps,new Set(['CS2'])),'missing')
  assert.equal(prerequisiteStatus(deps,undefined),'unknown')
  assert.equal(prerequisiteStatus(null,passed),'unknown')
  assert.equal(prerequisiteStatus([],undefined),'none')
})
