import { useEffect, useMemo, useRef, useState } from 'react'
import { skipOption, type Marks } from './marks'
import type { Cart } from './planner'
import { createMask } from './utils/bitwise'
import type { SolverInput, SolverPage } from './utils/worker'

type Reply = { input: SolverInput, result?: SolverPage, error?: Error }

export function useSolver(cart: Cart, blocked: bigint, marks: Marks, enabled = true) {
  const input = useMemo(() => {
    if (!enabled || !Object.keys(cart).length) return null
    const groups = Object.values(cart).map(({ id, target, options }) => ({
      id, target, options: options.filter(o => !skipOption(marks,o)).map(o => ({ id: o.id, code: o.code, mask: createMask(o.slots) })),
    }))
    return { groups, blocked }
  }, [cart, blocked, marks, enabled])
  const worker = useRef<Worker | null>(null)
  const [reply, setReply] = useState<Reply>()
  useEffect(() => {
    if (!input) return
    const w = new Worker(new URL('./utils/worker.ts', import.meta.url), { type: 'module' })
    worker.current = w
    w.onmessage = ({ data }: MessageEvent<SolverPage>) => setReply({ input, result: data })
    w.onerror = () => setReply({ input, error: new Error('排课计算失败，请调整课程组后重试') })
    w.postMessage(input)
    return () => { w.terminate(); worker.current = null }
  }, [input])
  const active = reply?.input === input ? reply : undefined
  const result = active?.result
  // A later page cannot disprove options that appeared on earlier pages.
  const complete = result?.page === 0 && !result.limitReached ? result : undefined
  const possible = useMemo(() => complete?.solutions.length ? new Set(complete.solutions.flatMap(s => s.ids)) : undefined, [complete])
  function changePage(page: number) {
    if (!worker.current || !result || page < 0) return
    setReply(undefined)
    worker.current.postMessage(page)
  }
  return { result, complete, possible, error: active?.error, pending: Boolean(input && !active), changePage }
}
