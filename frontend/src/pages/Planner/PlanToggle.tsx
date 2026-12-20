import { CalendarCheck, CalendarMinus, CalendarPlus, Minus, Plus } from 'lucide-react'
import { skipOption } from '../../marks'
import { useMarks } from '../../useMarks'
import type { CartOption } from '../../planner'

export type PlanActions = {
  planned: Map<string, CartOption>
  toggle: (options: CartOption[], remove: boolean) => void
}

export default function PlanToggle({ options, actions, scope, label }: {
  options: CartOption[], actions: PlanActions, scope: 'course' | 'section' | 'group', label: string
}) {
  const { index } = useMarks()
  const available = options.filter(o => actions.planned.has(o.id) || !skipOption(index, o))
  if (!available.length) return null
  const remaining = available.filter(option => !actions.planned.has(option.id))
  const added = !remaining.length
  const partial = !added && remaining.length < available.length
  const skipping = available.length < options.length
  const change = () => actions.toggle(added ? available : remaining, added)
  const pressed = partial ? 'mixed' : added
  if (scope === 'section') {
    return <button className="link" aria-pressed={pressed} onClick={change}>
      {added ? <><Minus />移出整班</> : <><Plus />{partial || skipping ? '加入剩余组' : '加入整班'}</>}
    </button>
  }
  const action = added ? '移出排课' : '加入排课'
  const course = scope === 'course'
  return <button className={'icon-btn plan-toggle' + (course ? ' quick-add' : '')}
    title={skipping && !added ? '加入排课，跳过标为不想选的班组' : course ? added ? '移出全部可见班组' : partial ? '加入剩余可见班组' : '加入全部可见班组' : action}
    aria-label={course ? label + action : action + ' ' + label} aria-pressed={pressed} onClick={change}>
    {added ? <><CalendarCheck /><CalendarMinus /></> : <CalendarPlus />}
  </button>
}
