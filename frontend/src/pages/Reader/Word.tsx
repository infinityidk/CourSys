import { useEffect, useRef } from 'react'
import { useQuery } from '@tanstack/react-query'
import { request } from '../../api'
import { Loading } from '../../ui'
import styles from './word.css?inline'

type WordProps = { id: string, data: ArrayBuffer, format: 'doc' | 'docx', zoom: number, onError: (message: string) => void }

async function wordDocument(data: ArrayBuffer, format: WordProps['format'], signal: AbortSignal) {
  const root = document.implementation.createHTMLDocument().body
  if (format === 'docx') {
    const { renderAsync } = await import('docx-preview')
    await renderAsync(data, root, root, {
      useBase64URL: true, renderAltChunks: false, renderComments: false, ignoreFonts: true,
    })
    if (!root.querySelector('section.docx')) throw new Error()
  } else {
    const response = await request('/preview/doc', { method: 'POST', body: data, signal })
    root.innerHTML = await response.text()
  }
  root.querySelectorAll('script, object, embed, iframe, link, meta, base, form').forEach(n => n.remove())
  root.querySelectorAll('a').forEach(a => a.removeAttribute('href'))
  const background = getComputedStyle(document.documentElement).getPropertyValue('--inset')
  return '<!doctype html><meta charset="utf-8">' +
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; img-src data:">' +
    '<style>html{background:' + background + '}' + styles + '</style><body class="' + format + '-paper">' + root.innerHTML + '</body>'
}

export default function Word({ id, data, format, zoom, onError }: WordProps) {
  const ref = useRef<HTMLIFrameElement>(null)
  const query = useQuery({
    queryKey: ['word-preview', id, format], staleTime: Infinity, gcTime: 0,
    queryFn: ({ signal }) => wordDocument(data, format, signal),
  })
  useEffect(() => {
    if (query.isError) return onError('无法读取这份 Word 文档')
    const el = ref.current
    if (!el) return
    function fit() {
      const body = el?.contentDocument?.body
      if (!el || !body || !el.clientWidth) return
      const width = body.querySelector('section.docx')?.getBoundingClientRect().width
      const natural = width ? width / Number(body.style.zoom || 1) : 794
      body.style.zoom = String(Math.min(1, (el.clientWidth - 40) / natural) * zoom / 100)
    }
    const resize = new ResizeObserver(fit)
    resize.observe(el)
    el.addEventListener('load', fit)
    fit()
    return () => {
      resize.disconnect()
      el.removeEventListener('load', fit)
    }
  }, [query.data, query.isError, zoom, onError])
  if (!query.data) return <Loading label="正在排版" />
  return <iframe title="Word 课程大纲" className="word-scroll" sandbox="allow-same-origin"
    referrerPolicy="no-referrer" srcDoc={query.data} ref={ref} />
}
