import assert from 'node:assert/strict'
import test from 'node:test'
import { filterCatalog, filterChoices, toggleFilter, type Filters, type SearchContext } from '../src/catalog.ts'
import { pinyinMatcher } from '../src/pinyin.ts'
import { createMask } from '../src/utils/bitwise.ts'
import { courses } from './fixtures.ts'

const user = { level: '1', grade: '2024', department: '数学系', major: null }
const first = courses[0]
const intro = first.classes[0]
const find = (q: string, f: Filters = {}, extra: Partial<SearchContext> = {}) => filterCatalog(courses,q,f,{ user,...extra })

test('name, code, teacher, practice teacher and note filter only matching groups', () => {
  assert.equal(find('cs203').courses[0].classes.length, 2)
  assert.equal(find('数据结构').courses.length, 1)
  assert.equal(find('刘老师').courses[0].classes[0].seq,'02')
  assert.equal(find('项目制').courses[0].classes[0].seq,'02')
  const classes = find('魏老师').courses[0].classes
  assert.equal(classes.length,1)
  assert.deepEqual(classes[0].groups.map(g => g.seq),['2'])
  assert.equal(intro.groups.length,2)
})

test('pinyin initials and full spellings work on first load and repeat searches', () => {
  const pinyin = pinyinMatcher()
  for (const query of ['SJJG','shujujiegou','SJJG']) assert.equal(find(query, {}, {pinyin}).courses[0].code,'CS203')
  assert.equal(find('yanglaoshi',{}, {pinyin}).courses[0].classes[0].groups.length,1)
})

test('day and period must match the same meeting, including a practice group', () => {
  assert.equal(find('CS203',{day:['1'],period:['2']}).courses.length,0)
  assert.equal(find('CS203',{day:['3'],period:['1']}).courses[0].classes.length,1)
  assert.equal(find('HSS209',{day:['3'],period:['5']}).courses.length,1)
  assert.equal(find('ME303',{day:['4']}).courses.length,0)
  assert.equal(find('ME303').courses.length,1)
})

test('credit filters combine equivalent TIS values and retain fractional and zero credits', () => {
  const items = ['3', '3.0', '1.50', '0.0', ''].map((credits, i) => ({ ...courses[i], credits }))
  assert.deepEqual(filterChoices(items).credits, ['0','1.5','3'])
  assert.equal(filterCatalog(items,'',{credits:['3']},{user}).courses.length,2)
  assert.equal(filterCatalog(items,'',{credits:['0']},{user}).courses.length,1)
})

test('faculty filters follow the actual class when departments differ', () => {
  const second = { ...first.classes[1], department: '物理系' }
  const altered = [{ ...first, classes: [intro,second] }]
  const f = toggleFilter({},'department','物理系')
  assert.deepEqual(filterCatalog(altered,'',f,{user}).courses[0].classes,[second])
  assert.ok(filterChoices(altered).department.includes('物理系'))
  assert.deepEqual(toggleFilter(f,'department','物理系').department,[])
})

test('full, selected conflict and blocked-time filters retain missing and disjoint data', () => {
  assert.equal(find('CS203',{hide:['full']}).courses[0].classes[0].groups.length,1)
  const occupied = createMask(intro.groups[0].slots)
  const selected = find('CS203',{hide:['selected']},{selectedMask:occupied}).courses
  assert.deepEqual(selected[0].classes[0].groups.map(g=>g.seq),['2'])
  assert.equal(find('CS203',{hide:['selected']}).courses[0].classes[0].groups.length,2)
  const blocked = find('CS203',{hide:['conflict']},{blocked:createMask(intro.slots)}).courses
  assert.equal(blocked[0].classes[0].seq,'02')
})

test('prerequisite and completed filters leave uncertain results visible', () => {
  const missing = {hide:['missing']}
  assert.equal(find('CS203',missing).unchecked,1)
  assert.equal(find('CS203',missing,{passed:new Set()}).courses.length,0)
  assert.equal(find('MA213',missing,{passed:new Set()}).unchecked,1)
  assert.equal(find('MA213',{hide:['completed']},{passed:new Set(['MA213'])}).courses.length,0)
})

test('multi-word queries must match one section and practice group, regardless of width or case', () => {
  assert.equal(find(' ＣＳ２０３  魏 ').courses[0].classes[0].groups[0].seq, '2')
  assert.equal(find('张老师 杨').courses[0].classes[0].groups.length, 1)
  assert.equal(find('Sjjg 刘', {}, {pinyin: pinyinMatcher()}).courses[0].classes[0].seq, '02')
  assert.equal(find('张 刘').courses.length, 0)
  assert.equal(find('魏 杨').courses.length, 0)
})

test('an incomplete or empty result never rules out individual options', () => {
  const query = { hide: ['conflict'] }
  const planned = new Map([['CS203-A', true]])
  for (const solutionMasks of [undefined, []]) {
    const filtered = find('CS203', query, { planned, solutionMasks })
    assert.equal(filtered.courses[0].classes[0].groups.length, 2)
  }
})

test('a complete plan checks cart membership and conflicts for outside courses', () => {
  const query = { hide: ['conflict'] }
  const planned = new Map([['CS203-A', true], ['CS203-B', true]])
  const possible = new Set(['CS203-B'])
  const context = { planned, possible, solutionMasks: [createMask(intro.slots)] }
  const filtered = find('CS203', query, context).courses
  assert.deepEqual(filtered[0].classes[0].groups.map(g => g.id), ['CS203-B'])
  assert.equal(find('张老师', query, { solutionMasks: context.solutionMasks }).courses.length, 0)
  assert.equal(find('MA213', query, context).courses.length, 1)
})
