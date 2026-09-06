import { hasConflict } from './bitwise.ts'
export type SolverOption = { id: string; mask: bigint; code: string }
export type SolverSolution = { ids: string[]; mask: bigint }
export type GroupInput = { id: string; target: number; options: SolverOption[] }
export type SolverResult = { solutions: SolverSolution[]; limitReached: boolean }
export const MAX_SOLUTIONS = 5_000_000

function generateCombinations(options: SolverOption[], target: number, maxSolutions: number): SolverResult {
    if (target === 0) return { solutions: [{ ids: [], mask: 0n }], limitReached: false }
    if (options.length < target) return { solutions: [], limitReached: false }
    const results: SolverSolution[] = []
    let limitReached = false
    function backtrack(start: number, currentIds: string[], currentMask: bigint, currentCodes: string[]) {
        if (limitReached) return
        if (currentIds.length === target) {
            if (results.length >= maxSolutions) {
                limitReached = true
                return
            }
            results.push({ ids: [...currentIds], mask: currentMask })
            return
        }
        for (let i = start; i < options.length; i++) {
            if (limitReached) break
            const opt = options[i]
            if (!hasConflict(currentMask, opt.mask) && !currentCodes.includes(opt.code)) {
                backtrack(i + 1, [...currentIds, opt.id], currentMask | opt.mask, [...currentCodes, opt.code])
            }
        }
    }
    backtrack(0, [], 0n, [])
    return { solutions: results, limitReached }
}

export function solve(groups: GroupInput[], blockedMask = 0n, maxSolutions = MAX_SOLUTIONS): SolverResult {
    let acc: SolverSolution[] = [{ ids: [], mask: 0n }]
    let limitReached = false
    for (const group of groups) {
        let commonMask = -1n
        for (const s of acc) commonMask &= s.mask
        if (group === groups[0]) commonMask = 0n
        const validOptions = group.options.filter(opt =>
            !hasConflict(opt.mask, blockedMask) && !hasConflict(opt.mask, commonMask)
        )
        const groupResult = generateCombinations(validOptions, group.target, maxSolutions)
        limitReached ||= groupResult.limitReached
        if (groupResult.solutions.length === 0) return { solutions: [], limitReached }
        const next: SolverSolution[] = []
        outer: for (const a of acc) {
            for (const b of groupResult.solutions) {
                if (!hasConflict(a.mask, b.mask)) {
                    if (next.length >= maxSolutions) {
                        limitReached = true
                        break outer
                    }
                    next.push({ ids: [...a.ids, ...b.ids], mask: a.mask | b.mask })
                }
            }
        }
        if (next.length === 0) return { solutions: [], limitReached }
        acc = next
    }
    return { solutions: acc, limitReached }
}

export function isOptionImpossible(
    optionId: string,
    optionMask: bigint,
    blockedMask: bigint,
    inCurrentPlan: boolean,
    solutions: SolverSolution[],
    validOptionIds: Set<string>,
    limitReached: boolean,
): boolean {
    if (hasConflict(optionMask, blockedMask)) return true
    if (limitReached || solutions.length === 0) return false
    if (inCurrentPlan) return !validOptionIds.has(optionId)
    return solutions.every(solution => hasConflict(solution.mask, optionMask))
}
