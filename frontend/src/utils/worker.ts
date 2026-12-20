import { paginate, type GroupInput, type SolverResult } from './solver'

export type SolverInput = { groups: GroupInput[], blocked: bigint }
export type SolverPage = SolverResult & { page: number }

let input: SolverInput
let cursor: ReturnType<typeof paginate>
let next = 0

self.onmessage = ({ data }: MessageEvent<SolverInput | number>) => {
  const page = typeof data === 'number' ? data : 0
  if (typeof data !== 'number') input = data
  if (!page || page < next) {
    cursor = paginate(input.groups, input.blocked)
    next = 0
  }
  while (next < page) {
    cursor()
    next++
  }
  const result: SolverPage = { ...cursor(), page }
  next++
  self.postMessage(result)
}
