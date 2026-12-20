import assert from 'node:assert/strict'
import test from 'node:test'
import {
  addOptions, cartOption, mergeGroups, optionsIn, readPlan, removeOptions, splitGroup, toggleTime,
} from '../src/planner.ts'
import { createMask, getBitIndex, hasConflict } from '../src/utils/bitwise.ts'
import { weekLayout } from '../src/utils/week.ts'
import { courses, exampleSchedule } from './fixtures.ts'

const current = '2026-20271', future = '2026-20272'

const example = (i: number, g = 0) => {
  const c = courses[i]
  return cartOption(c, c.classes[0], c.classes[0].groups[g])
}
const a = example(0), b = example(0,1), c = example(1)
const first = addOptions({},[a,b,a])
const both = addOptions(first,[a,c])

test('cart deduplicates within and across groups and preserves lecture and practice meetings', () => {
  assert.equal(optionsIn(both).size,3)
  assert.equal(first.CS203.options.length,2)
  assert.equal(both.MA213.options.length,1)
  assert.equal(a.slots.length,3)
  assert.equal(a.practiceFrom,2)
  assert.deepEqual(a.slots.slice(a.practiceFrom),courses[0].classes[0].groups[0].slots)
  assert.equal(addOptions(first,[a]),first)
})

test('merging, selecting two courses and splitting never duplicate a class', () => {
  const merged = mergeGroups(both,'CS203','二选一',['MA213','MA213'])
  assert.equal(Object.keys(merged).length,1)
  assert.equal(merged.CS203.options.length,3)
  merged.CS203.target = 2
  assert.equal(removeOptions(merged,[c.id]).CS203.target,1)
  assert.deepEqual([...optionsIn(splitGroup(merged,'CS203')).keys()],[a.id,b.id,c.id])
  assert.equal(both.CS203.name,a.name)
})

test('re-adding a section keeps its order and respects renamed or merged groups', () => {
  const merged = mergeGroups(both,'CS203','任选',['MA213'])
  const restored = addOptions(removeOptions(merged,[a.id]),[a])
  assert.deepEqual(restored,merged)
  const separate = addOptions(removeOptions(merged,[a.id,b.id]),[b,a])
  assert.equal(Object.keys(separate).length,2)
  assert.deepEqual(separate.CS203.options,[c])
  assert.deepEqual(separate['CS203-'].options,[a,b])
})

test('v2 files validate semester, times, targets and unique groups and reject unversioned carts', () => {
  const blocked = toggleTime([],3,1)
  const plan = {cart:both,blocked,avoidSelected:true}
  const file = {version:2,semester:current,...plan}
  assert.deepEqual(readPlan(JSON.parse(JSON.stringify(file)),current),plan)
  assert.throws(()=>readPlan(both,current),/格式/)
  assert.throws(()=>readPlan(file,future),/其他学期/)
  for (const bad of [
    null, { version:3 }, { ...file, avoidSelected: "false" }, { ...file, blocked: blocked.concat(blocked) }, { ...file,blocked:[{ ...blocked[0],day:0 }] },
    { ...file,blocked:[{ ...blocked[0],weeks:[31] }] },
    { ...file,cart:{ ...first,CS203:{ ...first.CS203,target:2 } } },
    { ...file,cart:{ ...both,MA213:{...both.MA213,options:[a]} } },
    { ...file,cart:{ ...first,CS203:{ ...first.CS203,options:[{ ...a,slots:[{day:8}] }] } } },
  ]) assert.throws(()=>readPlan(bad,current))
})

test('a blocked cell excludes all teaching weeks but only that day and period', () => {
  const blocked = toggleTime([],2,5)
  const mask = createMask(blocked)
  assert.equal(toggleTime(blocked,2,5).length,0)
  for (const w of [1,2,30]) assert.equal(hasConflict(mask,1n << getBitIndex(w,2,5)),true)
  assert.equal(hasConflict(mask,1n << getBitIndex(2,2,6)),false)
  assert.equal(hasConflict(mask,1n << getBitIndex(2,1,5)),false)
})

test('overlap in the all-weeks grid retains odd and even classes separately', () => {
  const items = exampleSchedule().courses.map((course, color) => ({...course,color}))
  const find = (week:number) => weekLayout(items,week).find(c=>c.day===2 && c.start===5)!
  assert.equal(find(0).lessons.length,2)
  assert.equal(find(1).lessons[0].item.id,'PHY105-1')
  assert.equal(find(2).lessons[0].item.id,'GE102-1')
})

test('removing visible candidates preserves hidden sections and unrelated groups', () => {
  const filtered = removeOptions(both, [a.id])
  assert.deepEqual(filtered.CS203.options, [b])
  assert.equal(filtered.MA213, both.MA213)
  assert.deepEqual(removeOptions(filtered, [b.id, c.id]), {})
  assert.equal(optionsIn(both).size, 3)
})

test('each period of every week has one distinct bit, invalid times have none', () => {
  const indices = new Set<bigint>()
  for (let week=1;week<=30;week++) for (let day=1;day<=7;day++) for (let period=1;period<=11;period++) {
    indices.add(getBitIndex(week,day,period))
  }
  assert.equal(indices.size,2310)
  assert.equal(getBitIndex(30,7,11),2309n)
  assert.equal(getBitIndex(0,7,11),-1n)
  assert.equal(createMask([{day:8,weeks:[1],period:[1,2],room:''}]),0n)
})
