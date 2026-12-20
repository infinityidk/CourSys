import assert from 'node:assert/strict'
import test from 'node:test'
import { paginate, isOptionImpossible, solve, type GroupInput } from '../src/utils/solver.ts'

function option(id: string, mask: bigint) {
  return { id, mask, code: id }
}

test('blocked options are pruned before solutions are enumerated', () => {
  const groups: GroupInput[] = [{
    id: 'group',
    target: 1,
    options: [option('blocked', 1n), option('available', 2n)],
  }]

  const result = solve(groups, 1n)

  assert.deepEqual(result.solutions.map(solution => solution.ids), [['available']])
  assert.equal(result.limitReached, false)
})

test('the solver reports truncation only when another solution exceeds the ceiling', () => {
  const exact = solve([{
    id: 'exact',
    target: 1,
    options: [option('a', 1n), option('b', 2n)],
  }], 0n, 2)
  assert.equal(exact.solutions.length, 2)
  assert.equal(exact.limitReached, false)

  const truncated = solve([{
    id: 'truncated',
    target: 1,
    options: [option('a', 1n), option('b', 2n), option('c', 4n)],
  }], 0n, 2)
  assert.equal(truncated.solutions.length, 2)
  assert.equal(truncated.limitReached, true)
})

test('options absent from an incomplete or empty result are not declared impossible', () => {
  assert.equal(isOptionImpossible('new', 1n, 0n, false, [], new Set(), false), false)
  assert.equal(
    isOptionImpossible('new', 1n, 0n, false, [{ ids: ['existing'], mask: 1n }], new Set(), true),
    false,
  )
})

test('complete results and blocked time still prove real conflicts', () => {
  const solutions = [{ ids: ['existing'], mask: 1n }]
  assert.equal(isOptionImpossible('new', 1n, 0n, false, solutions, new Set(), false), true)
  assert.equal(isOptionImpossible('new', 2n, 0n, false, solutions, new Set(), false), false)
  assert.equal(isOptionImpossible('blocked', 4n, 4n, false, solutions, new Set(), false), true)
})

test('a prefix limit cannot hide the only complete plan', () => {
  const groups = [
    { id: 'a', target: 1, options: [option('conflict', 1n), option('later', 2n)] },
    { id: 'b', target: 1, options: [option('only', 1n)] },
  ]
  assert.deepEqual(solve(groups, 0n, 1), {
    solutions: [{ ids: ['later', 'only'], mask: 3n }], limitReached: false,
  })
})

test('empty plans and duplicate codes across groups cannot satisfy a target', () => {
  assert.equal(solve([]).solutions.length, 0)
  assert.equal(solve([
    { id: 'a', target: 1, options: [option('same', 0n)] },
    { id: 'b', target: 1, options: [{ ...option('other', 2n), code: 'same' }] },
  ]).solutions.length, 0)
})

test('pages resume at the next complete multi-course combination', () => {
  const more = paginate([{ id: 'a', target: 2, options: [
    option('a', 1n), option('b', 2n), option('c', 4n),
  ] }], 0n, 2)
  const first = more()
  const last = more()
  assert.equal(first.limitReached, true)
  assert.equal(last.limitReached, false)
  assert.deepEqual([...first.solutions, ...last.solutions].map(s => s.ids), [['a','b'],['a','c'],['b','c']])
})

test('plans agree with exhaustive enumeration on 128 small overlapping catalogs', () => {
  let seed = 321
  const sample = (n: number) => {
    seed = (Math.imul(seed,1664525) + 1013904223) >>> 0
    return Math.floor(seed / 2**32 * n)
  }
  for (let round=0;round<128;round++) {
    const groups = Array.from({length: 3}, (_,g) => ({
      id: String(g), target: 1 + sample(2),
      options: Array.from({length: 1 + sample(3)}, (_,i) => ({
        id: g + '-' + i, code: String(sample(6)), mask: BigInt(sample(8)),
      })),
    }))
    const options = groups.flatMap(g => g.options)
    const blocked = BigInt(sample(3))
    const expected = []
    for (let bits=0;bits<2**options.length;bits++) {
      const chosen = options.filter((_,i) => bits & (1 << i))
      if (groups.some(g => g.options.filter(o => chosen.includes(o)).length !== g.target)) continue
      if (new Set(chosen.map(o => o.code)).size !== chosen.length) continue
      if (chosen.some((o,i) => (o.mask & blocked) || chosen.slice(i+1).some(p => p.mask & o.mask))) continue
      expected.push(chosen.map(o => o.id).join(','))
    }
    const solutions = solve(groups,blocked).solutions
    assert.deepEqual(solutions.map(s => s.ids.join(',')).sort(),expected.sort(),'round ' + round)
  }
})

test('a final pair of incompatible requirements prunes a huge unrelated search', () => {
  const groups = Array.from({length: 10},(_,i) => ({
    id: String(i), target:1, options:Array.from({length: 10},(_,j)=>option(i+'-'+j,0n)),
  }))
  groups.push({id:'a',target:1,options:[option('one',1n)]},{id:'b',target:1,options:[option('two',1n)]})
  assert.equal(solve(groups).solutions.length,0)
  assert.throws(() => paginate(groups,0n,0), RangeError)
})
