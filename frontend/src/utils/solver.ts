import { hasConflict } from './bitwise.ts'

export type SolverOption = { id: string, mask: bigint, code: string }
export type SolverSolution = { ids: string[], mask: bigint }
export type GroupInput = { id: string, target: number, options: SolverOption[] }
export type SolverResult = { solutions: SolverSolution[], limitReached: boolean }
export const PAGE_SIZE = 2_000

// Yield only complete plans. Holding a depth-first cursor lets the worker deliver
// the next page without materializing or truncating intermediate combinations.
export function* plans(input: GroupInput[], blocked = 0n): Generator<SolverSolution> {
  if (!input.length) return
  // Visit constrained groups first but keep each result in the user's course order.
  const groups = input.map((group, position) => ({
    ...group, position, options: group.options.filter(o => !hasConflict(o.mask, blocked)),
  })).sort((a,b) => a.options.length - b.options.length)
  if (groups.some(g => !Number.isInteger(g.target) || g.target < 1 ||
    g.target > new Set(g.options.map(o => o.code)).size)) return

  const ids: string[][] = input.map(() => [])
  const chosen = new Set<string>()
  function* search(index: number, start: number, remaining: number, mask: bigint): Generator<SolverSolution> {
    if (!remaining) {
      if (index + 1 === groups.length) yield { ids: ids.flat(), mask }
      else yield* search(index + 1, 0, groups[index + 1].target, mask)
      return
    }
    const { options, position } = groups[index]
    // Prune a whole branch if any later group has no usable class left.
    for (let j = index + 1; j < groups.length; j++) {
      if (!groups[j].options.some(o => !chosen.has(o.code) && !hasConflict(mask, o.mask))) return
    }
    for (let i = start; i <= options.length - remaining; i++) {
      const option = options[i]
      if (chosen.has(option.code) || hasConflict(mask, option.mask)) continue
      ids[position].push(option.id)
      chosen.add(option.code)
      yield* search(index, i + 1, remaining - 1, mask | option.mask)
      chosen.delete(option.code)
      ids[position].pop()
    }
  }
  yield* search(0, 0, groups[0].target, 0n)
}

export function paginate(input: GroupInput[], blocked = 0n, size = PAGE_SIZE) {
  if (!Number.isSafeInteger(size) || size < 1) throw new RangeError('Invalid page size')
  const cursor = plans(input, blocked)
  let next = cursor.next()
  return (): SolverResult => {
    const solutions: SolverSolution[] = []
    while (!next.done && solutions.length < size) {
      solutions.push(next.value)
      next = cursor.next()
    }
    return { solutions, limitReached: !next.done }
  }
}

export function solve(groups: GroupInput[], blocked = 0n, maxSolutions = PAGE_SIZE): SolverResult {
  return paginate(groups, blocked, maxSolutions)()
}

export function isOptionImpossible(
  optionId: string, optionMask: bigint, blockedMask: bigint, inCurrentPlan: boolean,
  solutions: SolverSolution[], validOptionIds: Set<string>, incomplete: boolean,
): boolean {
  if (hasConflict(optionMask, blockedMask)) return true
  if (incomplete || !solutions.length) return false
  if (inCurrentPlan) return !validOptionIds.has(optionId)
  return solutions.every(solution => hasConflict(solution.mask, optionMask))
}
