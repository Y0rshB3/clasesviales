// Visor PDF (pdf.js) con caché de documentos para pasar de página al instante.
import * as pdfjs from 'pdfjs-dist'
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import { platform } from './platform'

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl

const docs = new Map<string, { task: ReturnType<typeof pdfjs.getDocument>; doc: Promise<PDFDocumentProxy> }>()

export function loadPdf(resourceId: string): Promise<PDFDocumentProxy> {
  let entry = docs.get(resourceId)
  if (!entry) {
    const task = pdfjs.getDocument({ url: platform.resourceUrl(resourceId) })
    entry = { task, doc: task.promise }
    entry.doc.catch(() => docs.delete(resourceId))
    docs.set(resourceId, entry)
    // Se conservan como máximo 6 documentos abiertos.
    if (docs.size > 6) {
      const first = docs.keys().next().value as string
      docs.get(first)?.task.destroy().catch(() => {})
      docs.delete(first)
    }
  }
  return entry.doc
}

/** Dibuja una página ajustada al tamaño disponible (contener). */
export async function renderPage(
  canvas: HTMLCanvasElement,
  resourceId: string,
  pageNumber: number,
  box: { width: number; height: number },
): Promise<{ pageCount: number }> {
  const doc = await loadPdf(resourceId)
  const n = Math.min(Math.max(1, pageNumber), doc.numPages)
  const page = await doc.getPage(n)
  const base = page.getViewport({ scale: 1 })
  const scale = Math.max(0.1, Math.min(box.width / base.width, box.height / base.height))
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const viewport = page.getViewport({ scale: scale * dpr })
  // Se dibuja fuera de pantalla y luego se copia: no hay parpadeo al cambiar de página.
  const off = document.createElement('canvas')
  off.width = Math.floor(viewport.width)
  off.height = Math.floor(viewport.height)
  await page.render({ canvas: off, viewport }).promise
  canvas.width = off.width
  canvas.height = off.height
  canvas.style.width = `${Math.floor(viewport.width / dpr)}px`
  canvas.style.height = `${Math.floor(viewport.height / dpr)}px`
  canvas.getContext('2d')?.drawImage(off, 0, 0)
  // Prepara la siguiente página.
  if (n < doc.numPages) doc.getPage(n + 1).catch(() => {})
  return { pageCount: doc.numPages }
}

export async function pageCount(resourceId: string): Promise<number> {
  return (await loadPdf(resourceId)).numPages
}

/** Texto de las páginas indicadas (para el asistente de IA). */
export async function extractText(resourceId: string, from: number, to: number): Promise<string> {
  const doc = await loadPdf(resourceId)
  const out: string[] = []
  for (let i = Math.max(1, from); i <= Math.min(to, doc.numPages); i++) {
    const page = await doc.getPage(i)
    const content = await page.getTextContent()
    const text = content.items.map((it) => ('str' in it ? it.str : '')).join(' ').replace(/\s+/g, ' ').trim()
    if (text) out.push(`[Página ${i}] ${text}`)
  }
  return out.join('\n')
}

/** Líneas de texto de una página, en orden de lectura. */
async function pageLines(doc: PDFDocumentProxy, n: number): Promise<string[]> {
  const page = await doc.getPage(n)
  const content = await page.getTextContent()
  let line = ''
  let prevEnd: number | null = null
  const lines: string[] = []
  for (const it of content.items) {
    if (!('str' in it)) continue
    // Entre dos trozos de la misma línea va un espacio solo si hay un hueco visible.
    const x = it.transform[4]
    const size = Math.abs(it.transform[0]) || 10
    if (prevEnd !== null && line && !line.endsWith(' ') && !it.str.startsWith(' ') && x - prevEnd > size * 0.15) line += ' '
    line += it.str
    prevEnd = x + it.width
    if (it.hasEOL) {
      lines.push(line)
      line = ''
      prevEnd = null
    }
  }
  if (line) lines.push(line)
  return lines
}

/**
 * Todo el texto del documento, respetando los saltos de línea (para separar artículos).
 * Cada página empieza con un salto de página (`\f`): así se sabe en qué página está cada artículo.
 */
export async function extractDocumentText(resourceId: string, onProgress?: (page: number, total: number) => void): Promise<string> {
  const doc = await loadPdf(resourceId)
  const pages: string[] = []
  for (let i = 1; i <= doc.numPages; i++) {
    pages.push((await pageLines(doc, i)).join('\n'))
    onProgress?.(i, doc.numPages)
  }
  return pages.join('\n\f')
}

/** Líneas de cada página entre `from` y `to` (para convertir páginas en diapositivas). */
export async function extractPageLines(
  resourceId: string,
  from: number,
  to: number,
  onProgress?: (done: number, total: number) => void,
): Promise<string[][]> {
  const doc = await loadPdf(resourceId)
  const first = Math.max(1, from)
  const last = Math.min(to, doc.numPages)
  const out: string[][] = []
  for (let i = first; i <= last; i++) {
    out.push(await pageLines(doc, i))
    onProgress?.(i - first + 1, last - first + 1)
  }
  return out
}
