import { createMask } from './bitwise'
import { solve } from './solver'
import type { GroupInput } from './solver'
import type { Slot } from '../bindings/Slot'
type RawOption = { id: string; slots: Slot[]; code: string }
type RawGroup = { id: string; target: number; options: RawOption[] }
type Msg = { type: 'SYNC_GROUPS'; groups: RawGroup[]; blocked: Slot[] }
self.onmessage = (e: MessageEvent<Msg>) => {
    if (e.data.type === 'SYNC_GROUPS') {
        const groups: GroupInput[] = e.data.groups.map(g => ({
            id: g.id, target: g.target,
            options: g.options.map(o => ({ id: o.id, mask: createMask(o.slots), code: o.code }))
        }))
        const blockedMask = createMask(e.data.blocked)
        const result = solve(groups, blockedMask)
        const validOptionIds = new Set<string>()
        result.solutions.forEach(solution => solution.ids.forEach(id => validOptionIds.add(id)))
        self.postMessage({
            type: 'RESULT',
            count: result.solutions.length,
            solutions: result.solutions,
            validOptionIds,
            limitReached: result.limitReached,
        })
    }
}
