import { useState } from 'react'
import { CalendarOff, CalendarRange, ChevronDown, Pencil, Trash2, X } from 'lucide-react'
import { skipOption } from '../../marks'
import { useMarks } from '../../useMarks'
import { distinctCourses, mergeGroups, removeOptions, splitGroup, type Cart, type CartGroup, type CartOption, type EditPlan, type Plan } from '../../planner'
import { createMask, hasConflict } from '../../utils/bitwise'
import { DAYS, formatCredits, formatSlot, periodRange } from '../../utils/format'
import { PAGE_SIZE } from '../../utils/solver'
import type { useSolver } from '../../useSolver'
import { Dialog, Empty, ErrorNotice } from '../../ui'
import BlockedModal from './BlockedModal'
import PlanFiles from './PlanFiles'
import SolutionModal from './SolutionModal'
import './planner.css'

type Props = {
  semester: string
  plan: Plan
  edit: EditPlan
  open: (option: CartOption) => void
  solver: ReturnType<typeof useSolver>
  mask: bigint
  options: Map<string, CartOption>
}

function GroupRow({ group, cart, edit, blocked, possible, open }: {
  group: CartGroup, cart: Cart, edit: EditPlan,
  blocked: bigint, possible?: Set<string>, open: Props['open']
}) {
  const [dialog, setDialog] = useState<'rename' | 'remove'>()
  const { index } = useMarks()
  const [expanded, setExpanded] = useState(true)
  const { id, name, options, target } = group
  const others = Object.values(cart).filter(g => g.id !== id)
  const remove = (list: CartOption[]) => edit({ cart: removeOptions(cart, list.map(o => o.id)) })
  const count = distinctCourses(options)
  const single = count === 1 && options[0].name === name
  return <section className="plan-group">
    <div className="group-header">
      <button className="group-title" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}
        title={single ? options[0].code + '  ' + formatCredits(options[0].credits) + ' 学分' : name}>
        <ChevronDown /><strong>{name}</strong>
        {!expanded && <small>{options.length}</small>}
      </button>
      <button className="icon-btn" aria-label={'编辑课程组' + name} title="编辑课程组" onClick={() => setDialog('rename')}><Pencil /></button>
      <button className="icon-btn remove" aria-label={'移除课程组' + name} title="移除课程组" onClick={() => setDialog('remove')}><Trash2 /></button>
    </div>
    {count > 1 && <label className="row group-target">{count} 门选
      <select aria-label={name + '目标门数'} value={target} onChange={e => edit({ cart: { ...cart, [id]: { ...group, target: Number(e.target.value) } } })}>
        {Array.from({length: count}, (_,i) => <option key={i}>{i + 1}</option>)}
      </select>门</label>}
    {expanded && options.map(option => {
      const skip = skipOption(index,option)
      const conflict = hasConflict(createMask(option.slots), blocked) || (possible && !possible.has(option.id))
      const teachers = Array.from(new Set([option.classTeacher, option.groupTeacher].filter(Boolean)))
      const times = new Set(option.slots.map(s => DAYS[s.day - 1] + ' ' + periodRange(s.period)))
      return <div key={option.id} className="plan-option">
        <button className="option-open" onClick={() => open(option)}
          title={option.slots.map(formatSlot).join('\n') || '查看教学班'}>
          {!single && <strong>{option.name}</strong>}
          <span className="option-teachers">
            <span>{option.section}</span>
            <span>{teachers.join('、') || '教师待定'}</span>
            {skip ? <small>不想选</small> : conflict && <small>冲突</small>}
          </span>
          <span className="option-times">{times.size
            ? Array.from(times, time => <span key={time}>{time}</span>) : '时间待定'}</span>
        </button>
        <button className="icon-btn remove" title="移除" aria-label={'移除' + option.name + option.section} onClick={() => remove([option])}><X /></button>
      </div>
    })}
    {dialog === 'rename' && <Dialog title="编辑课程组" onClose={() => setDialog(undefined)}>
      <form className="stack" onSubmit={e => {
        e.preventDefault()
        const form = new FormData(e.currentTarget)
        const name = String(form.get('name')).trim()
        if (name) {
          edit({ cart: mergeGroups(cart, id, name, form.getAll('merge').map(String)) })
          setDialog(undefined)
        }
      }}>
        <input aria-label="课程组名称" name="name" autoFocus required pattern=".*\S.*" maxLength={80} defaultValue={name} />
        {others.length > 0 && <details className="disclosure">
          <summary>合并其他课程组</summary>
          {others.map(g => <label key={g.id} className="row merge-choice">
            <input type="checkbox" name="merge" value={g.id} />{g.name}
          </label>)}
        </details>}
        <footer>
          {count > 1 && <button className="link" type="button" onClick={() => {
            edit({ cart: splitGroup(cart, id) }); setDialog(undefined)
          }}>拆分为独立课程</button>}
          <button className="btn primary push">保存</button>
        </footer>
      </form>
    </Dialog>}
    {dialog === 'remove' && <Dialog title={'移除「' + name + '」？'} hasCancel onClose={() => setDialog(undefined)}>
      <p>将从草稿移除 {options.length} 个班组。</p>
      <footer><button className="btn" onClick={() => setDialog(undefined)}>取消</button>
        <button className="btn negative" onClick={() => remove(options)}>移除</button></footer>
    </Dialog>}
  </section>
}

export default function Planner({ semester, plan, edit, open, mask, options, solver }: Props) {
  const [modal, setModal] = useState<'blocked' | 'preview'>()
  const { cart, blocked, avoidSelected } = plan
  const { result, error, pending } = solver
  const size = result && result.page * PAGE_SIZE + result.solutions.length
  const close = () => setModal(undefined)

  return <aside className="planner" aria-label="排课">
    <div className="plan-heading">
      <h2>候选班组{options.size > 0 && <small>{options.size}</small>}</h2>
      <PlanFiles semester={semester} plan={plan} edit={edit} />
    </div>
    <div className="plan-groups">
      {!options.size && <Empty title="还没有候选课程" />}
      {Object.values(cart).map(group => <GroupRow key={group.id} group={group} blocked={mask}
        open={open} possible={solver.possible} cart={cart} edit={edit} />)}
    </div>
    <div className="plan-actions">
      {error && <ErrorNotice error={error} />}
      <div className="plan-settings">
        <button className="link" onClick={() => setModal('blocked')}><CalendarOff />不排课时间{blocked.length > 0 && <span>{blocked.length}</span>}</button>
        <label><input type="checkbox" checked={avoidSelected} onChange={e => edit({ avoidSelected: e.target.checked })} />避开已选课程</label>
      </div>
      {options.size > 0 && <button className="btn primary" disabled={!size} onClick={() => setModal('preview')}>
        {pending ? <span className="spinner" /> : <CalendarRange />}
        {size === 0 ? '暂无可行方案' : '预览课表'}
        {size ? <span className="solution-count">{size}{result?.limitReached && '+'}</span> : null}
      </button>}
    </div>
    {modal === 'blocked' && <BlockedModal initial={blocked} onClose={close} onSave={times => { edit({ blocked: times }); close() }} />}
    {modal === 'preview' && <SolutionModal options={options} solver={solver} semester={semester} onClose={close} open={option => { close(); open(option) }} />}
  </aside>
}
