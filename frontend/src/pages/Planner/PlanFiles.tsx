import { useEffect, useRef, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Check, FileDown, FileUp } from 'lucide-react'
import { post } from '../../api'
import { readPlan, type Plan, type EditPlan } from '../../planner'
import { Dialog, ErrorNotice } from '../../ui'

export default function PlanFiles({ semester, plan, edit }: { semester: string, plan: Plan, edit: EditPlan }) {
  const file = useRef<HTMLInputElement>(null)
  const [imported, setImported] = useState<Plan>()
  const [error, setError] = useState<unknown>()
  const save = useMutation({ mutationFn: (draft: Plan) => post('/export/planner', { version: 2, semester, ...draft }) })

  const { data, reset } = save
  useEffect(() => {
    if (data?.status !== 200) return
    const timer = setTimeout(reset, 2500)
    return () => clearTimeout(timer)
  }, [data,reset])

  async function load(source?: File) {
    if (!source) return
    save.reset()
    setError(undefined)
    try {
      if (source.size > 10 * 1024 * 1024) throw new Error('排课文件超过 10 MB')
      setImported(readPlan(JSON.parse(await source.text()), semester))
    } catch (err) {
      setError(err instanceof SyntaxError ? new Error('无法读取此文件，请选择 CourSys 导出的 JSON 文件') : err)
    }
  }
  return <>
    {save.error && <Dialog title="导出失败" onClose={save.reset}><ErrorNotice error={save.error} /></Dialog>}
    <input type="file" hidden accept=".json" ref={file} onChange={e => {
      void load(e.target.files?.[0])
      e.target.value = ''
    }} />
    <button className="icon-btn" title="导入方案" aria-label="导入" disabled={save.isPending} onClick={() => file.current?.click()}><FileUp /></button>
    {(Boolean(Object.keys(plan.cart).length) || Boolean(plan.blocked.length)) &&
      <button className="icon-btn" title="导出方案" aria-label="导出方案" disabled={save.isPending} onClick={() => save.mutate(plan)}>
        {save.data?.status === 200 && save.variables === plan ?
          <><Check className="good-text" /><span className="sr-only" role="status">方案已保存</span></> : <FileDown />}
      </button>}
    {error != null && <Dialog title="导入失败" onClose={() => setError(undefined)}><ErrorNotice error={error} /></Dialog>}
    {imported && <Dialog title="导入排课方案" hasCancel onClose={() => setImported(undefined)}>
      <p>文件包含 {Object.keys(imported.cart).length} 个课程组和 {imported.blocked.length} 节不排课时间。导入后将替换这个学期的草稿。</p>
      <footer><button className="btn" onClick={() => setImported(undefined)}>取消</button>
        <button className="btn primary" onClick={() => { edit(imported); setImported(undefined) }}>确认导入</button></footer>
    </Dialog>}
  </>
}
