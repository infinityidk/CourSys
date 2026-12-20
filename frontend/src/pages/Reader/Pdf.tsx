import { useEffect, useRef, useState } from 'react'
import { AnnotationMode, getDocument, GlobalWorkerOptions } from 'pdfjs-dist'
import worker from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
import type { PDFViewer } from 'pdfjs-dist/web/pdf_viewer.mjs'
import viewerCss from 'pdfjs-dist/web/pdf_viewer.css?inline'
import { Loading } from '../../ui'

GlobalWorkerOptions.workerSrc = worker
// PDF.js also ships UI rules for global classes such as .dialog.
const scopedCss = '@scope (.pdf-scroll) {' + viewerCss.replaceAll(':root', ':scope') + '}'
const resources = import.meta.env.DEV ? '/node_modules/pdfjs-dist/' : '/pdf/'

type PdfProps = { data: ArrayBuffer, zoom: number, onPage: (page: string) => void, onError: (message: string) => void }

export default function Pdf({ data, zoom, onPage, onError }: PdfProps) {
  const container = useRef<HTMLDivElement>(null)
  const viewRef = useRef<PDFViewer | null>(null)
  const [ready, setReady] = useState(false)
  useEffect(() => {
    const el = container.current!
    const controller = new AbortController()
    const failed = () => { if (!controller.signal.aborted) onError('无法读取这份 PDF') }
    // PDF.js transfers its buffer to the worker. Keep the original for Save.
    const task = getDocument({
      data: data.slice(0), cMapUrl: resources + 'cmaps/', cMapPacked: true,
      standardFontDataUrl: resources + 'standard_fonts/', wasmUrl: resources + 'wasm/',
      iccUrl: resources + 'iccs/', maxImageSize: 20_000_000,
    })
    Promise.all([task.promise, import('pdfjs-dist/web/pdf_viewer.mjs')]).then(([file, pdf]) => {
      if (controller.signal.aborted) return
      const eventBus = new pdf.EventBus()
      const options = {
        container: el, eventBus, abortSignal: controller.signal,
        annotationMode: AnnotationMode.DISABLE, enableAutoLinking: false,
        removePageBorders: true, maxCanvasPixels: 12_000_000,
      }
      const view = new pdf.PDFViewer(options)
      viewRef.current = view
      const track = () => onPage(view.currentPageNumber + ' / ' + file.numPages)
      eventBus.on('pagechanging', track)
      eventBus.on('pagesinit', () => { track(); setReady(true) })
      eventBus.on('pagerendered', ({ error }: { error?: unknown }) => { if (error) failed() })
      view.setDocument(file)
    }).catch(failed)
    return () => {
      viewRef.current?.setDocument(null)
      viewRef.current = null
      controller.abort()
      void task.destroy()
    }
  }, [data, onPage, onError])
  useEffect(() => {
    const viewer = viewRef.current
    if (!viewer || !ready) return
    const el = container.current!
    const fit = () => {
      const page = viewer.getPageView(0)
      if (!page || !el.clientWidth) return
      const width = page.width / page.scale
      viewer.currentScale = Math.min(1, (el.clientWidth - 36) / width) * zoom / 100
    }
    const resize = new ResizeObserver(fit)
    resize.observe(el)
    fit()
    return () => resize.disconnect()
  }, [ready, zoom])
  return <>
    <div className="pdf-scroll" ref={container}><div className="pdfViewer" /><style>{scopedCss}</style></div>
    {!ready && <Loading label="正在排版" />}
  </>
}
