import { lazy, Suspense, useState } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { Download, Minus, Plus } from 'lucide-react'
import { ApiError, request } from '../../api'
import type { Course } from '../../bindings/Course'
import { documentFormat } from '../../documents'
import { Dialog, Empty, ErrorNotice, Loading } from '../../ui'
import './reader.css'

const Pdf = lazy(() => import('./Pdf'))
const Word = lazy(() => import('./Word'))

export default function Syllabus({ course, close }: { course: Course, close: () => void }) {
  const [zoom, setZoom] = useState(100)
  const [page, setPage] = useState('')
  const [problem, setProblem] = useState('')
  const query = useQuery({
    queryKey: ['syllabus', course.id], gcTime: 0, staleTime: Infinity,
    queryFn: async ({ signal }) => {
      const response = await request('/syllabus/' + encodeURIComponent(course.id), { signal })
      const data = await response.arrayBuffer().catch(() => {
        throw new ApiError(502, '课程大纲加载中断')
      })
      const format = documentFormat(new Uint8Array(data))
      return { data, format }
    },
  })
  const missing = query.error instanceof ApiError && query.error.status === 404
  const doc = query.data
  const save = useMutation({
    mutationFn: async () => {
      if (!doc) return
      const fields = new URLSearchParams({ code: course.code, extension: doc.format })
      await request('/export/syllabus?' + fields, { method: 'POST', body: doc.data })
    },
  })
  const fallback = doc?.format === 'bin' ? '暂不支持预览此格式' : problem
  const subtitle = doc && doc.format !== 'bin' ? doc.format.toUpperCase() : '课程大纲'
  if (query.isError || fallback) return <Dialog title={course.name} subtitle={subtitle} onClose={close}>
    {missing ? <Empty title="暂无课程大纲" /> : fallback ? <Empty title={fallback}>
      <button className="btn" aria-label="保存原件" disabled={save.isPending} onClick={() => save.mutate()}>
        <Download />保存原件
      </button>
    </Empty> : <ErrorNotice error={query.error} retry={query.refetch} />}
    {save.isError && <ErrorNotice error={save.error} />}
  </Dialog>
  const tools = doc && <div className="reader-tools">
    {page && <span className="muted reader-pages">{page}</span>}
    <button className="icon-btn" aria-label="缩小" title="缩小" disabled={zoom <= 50} onClick={() => setZoom(zoom - 10)}><Minus /></button>
    <button className="reader-scale" aria-label="重置缩放" title="重置缩放" onClick={() => setZoom(100)}>{zoom}%</button>
    <button className="icon-btn" aria-label="放大" title="放大" disabled={zoom >= 200} onClick={() => setZoom(zoom + 10)}><Plus /></button>
    <button className="icon-btn" aria-label="保存原件" title="保存原件" disabled={save.isPending} onClick={() => save.mutate()}><Download /></button>
  </div>
  return <Dialog title={course.name} subtitle={subtitle} size="reader" tools={tools} onClose={close}>
    <div className="reader-body">
      {save.isError && <ErrorNotice error={save.error} retry={() => save.mutate()} />}
      <Suspense fallback={<Loading label="正在打开大纲" />}>
        {!doc ? <Loading label="正在读取大纲" /> : doc.format === 'pdf'
          ? <Pdf data={doc.data} zoom={zoom} onPage={setPage} onError={setProblem} />
          : doc.format !== 'bin' && <Word id={course.id} data={doc.data} format={doc.format} zoom={zoom} onError={setProblem} />}
      </Suspense>
    </div>
  </Dialog>
}
