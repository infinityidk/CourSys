import assert from 'node:assert/strict'
import test from 'node:test'
import { isOptionImpossible, solve, type GroupInput } from '../src/utils/solver.ts'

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
