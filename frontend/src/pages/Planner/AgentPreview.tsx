import { useQuery } from '@tanstack/react-query'
import { catalogQuery, scheduleQuery } from '../../api'
import type { AgentPlan } from '../../bindings/AgentPlan'
import { previewOptions, type CartOption } from '../../planner'
import { Dialog, Empty, ErrorNotice, Loading } from '../../ui'
import { formatSemester } from '../../utils/format'
import { optionEvents } from '../../utils/week'
import WeekBoard from '../../WeekBoard'

export default function AgentPreview({ plan, onClose, onAccept }: {
  plan: AgentPlan, onClose: () => void, onAccept: (plan: AgentPlan, options: CartOption[]) => void
}) {
  const { semester, ids, avoidSelected } = plan
  const catalog = useQuery({ ...catalogQuery(semester), refetchOnMount: 'always' })
  const schedule = useQuery({ ...scheduleQuery(semester), enabled: avoidSelected, refetchOnMount: 'always' })
  const error = catalog.error ?? (avoidSelected && schedule.error)
  const pending = catalog.isFetching || (avoidSelected && schedule.isFetching)
  const existing = avoidSelected ? schedule.data?.courses ?? [] : []
  const options = catalog.data && previewOptions(ids, catalog.data.courses, existing)
  const title = formatSemester(semester)
  const added = options?.reduce((sum, o) => sum + Number(o.credits), 0)
  return <Dialog title="排课预览" subtitle={title} size="wide" onClose={onClose}>
    {error ? <ErrorNotice error={error} /> : pending ? <Loading label="正在核对课表" /> :
      !options ? <Empty title="课表已变动，请重新排课" /> : <>
        <WeekBoard items={[
          ...existing.map((c, i) => ({ ...c, label: '已选', color: i + options.length })),
          ...options.flatMap(optionEvents),
        ]} title={title + '助手排课方案'} controls={<strong>新增 {options.length} 门 · {added} 学分</strong>} />
        <footer>
          <button className="btn primary" onClick={() => onAccept(plan, options)}>加入排课草稿</button>
        </footer>
      </>}
  </Dialog>
}
