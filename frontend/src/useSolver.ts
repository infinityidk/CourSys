import { useEffect, useMemo, useState } from 'react'
import { post } from './api'
import type { Slot } from './bindings/Slot'
import type { SolverPage } from './bindings/SolverPage'
import { skipOption, type Marks } from './marks'
import type { Cart } from './planner'

type Input = {
  groups: { target: number, options: { id: string, code: string, slots: Slot[] }[] }[]
  blocked: Slot[]
}
type Position = { input: Input, cursors: number[][] }
type Reply = { position: Position, data?: SolverPage, error?: Error }

export function useSolver(cart: Cart, blocked: Slot[], marks: Marks, enabled = true) {
  const first = useMemo<Position | null>(() => {
    if (!enabled || !Object.keys(cart).length) return null
    const groups = Object.values(cart).map(({ target, options }) => ({
      target, options: options.filter(o => !skipOption(marks, o)).map(({ id, code, slots }) => ({ id, code, slots })),
    }))
    return { input: { groups, blocked }, cursors: [] }
  }, [cart, blocked, marks, enabled])
  const [current, setCurrent] = useState<Position>()
  const position = current && current.input === first?.input ? current : first
  const [reply, setReply] = useState<Reply>()
  useEffect(() => {
    if (!position) return
    const controller = new AbortController()
    const { input, cursors } = position
    post('/solve', { ...input, after: cursors.at(-1) }, controller.signal)
      .then(response => response.json())
      .then(data => { if (!controller.signal.aborted) setReply({ position, data }) })
      .catch(error => { if (!controller.signal.aborted) setReply({ position, error }) })
    return () => controller.abort()
  }, [position])
  const active = reply?.position === position ? reply : undefined
  const result = active?.data && { ...active.data, page: active.position.cursors.length }
  // A partial page cannot disprove an option on any other page.
  const complete = result?.page === 0 && !result.next ? result.solutions : undefined
  const possible = useMemo(() => complete?.length ? new Set(complete.flat()) : undefined, [complete])
  function changePage(page: number) {
    if (!position || !result || page < 0 || Math.abs(result.page - page) !== 1) return
    if (page > result.page && !result.next) return
    const cursors = page < result.page ? position.cursors.slice(0, page) : [...position.cursors, result.next!]
    setCurrent({ input: position.input, cursors })
  }
  return { result, complete, possible, error: active?.error, pending: Boolean(position && !active), changePage }
}
