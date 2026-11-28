// Convertir páginas de un PowerPoint o PDF en diapositivas editables, sin IA.
// El texto viene de pdf.js, línea por línea.
import type { Slide, SlideLayout } from '@shared/types'

const MAX_BULLETS = 6
/** «3», «3 / 12», «Página 3», «Pág. 3 de 12». */
const PAGE_NUMBER = /^(p[áa]g(ina)?\.?\s*)?\d{1,3}(\s*(\/|de)\s*\d{1,3})?$/i
const TRAILING_NUMBER = /\s*\d{1,3}\s*(\/|de)\s*\d{1,3}$/i

const norm = (l: string) => l.replace(/\s+/g, ' ').trim()
const key = (l: string) => norm(l).toLowerCase()

/**
 * Quita lo que no es contenido: números de página y los encabezados o pies que se
 * repiten en la mitad de las páginas o más (por ejemplo, «Normas de tránsito · 2 / 6»).
 */
export function cleanPages(pages: string[][]): string[][] {
  const count = new Map<string, number>()
  for (const p of pages) {
    const seen = new Set<string>()
    for (const l of p) {
      seen.add(key(l))
      seen.add(key(l).replace(TRAILING_NUMBER, '').trim())
    }
    for (const k of seen) if (k) count.set(k, (count.get(k) ?? 0) + 1)
  }
  const min = Math.max(3, Math.ceil(pages.length / 2))
  const repeated = (k: string) => pages.length >= 3 && (count.get(k) ?? 0) >= min
  return pages.map((p) =>
    p
      .map(norm)
      .filter((l) => l && !/^[•·\-–*]+$/.test(l) && !PAGE_NUMBER.test(l))
      .filter((l) => !repeated(key(l)) && !repeated(key(l).replace(TRAILING_NUMBER, '').trim())),
  )
}

/** Une los renglones partidos: si el siguiente empieza en minúscula, sigue la misma idea. */
function joinWrapped(lines: string[]): string[] {
  const out: string[] = []
  for (const l of lines) {
    const prev = out[out.length - 1]
    if (prev !== undefined && /^[a-záéíóúñü(]/.test(l) && !/[.:;!?]$/.test(prev)) out[out.length - 1] = `${prev} ${l}`
    else out.push(l)
  }
  return out
}

export interface SlideText {
  layout: SlideLayout
  title: string
  body: string
  notes: string
}

/**
 * Una página como diapositiva: la primera línea es el título y el resto, viñetas.
 * La primera página de la presentación es la portada. Devuelve `null` si la página
 * no tiene texto (solo imágenes): esa conviene traerla igual que el original.
 */
export function pageToSlide(lines: string[], opts: { cover: boolean }): SlideText | null {
  const clean = joinWrapped(lines.map(norm).filter(Boolean))
  if (!clean.length) return null
  const [first, ...rest] = clean
  const title = first.slice(0, 200)
  if (opts.cover) return { layout: 'title', title, body: rest.slice(0, 2).join(' · ').slice(0, 2000), notes: overflow(rest.slice(2)) }
  if (!rest.length) return { layout: 'big_text', title, body: '', notes: '' }
  return { layout: 'bullets', title, body: rest.slice(0, MAX_BULLETS).join('\n'), notes: overflow(rest.slice(MAX_BULLETS)) }
}

function overflow(lines: string[]): string {
  return lines.length ? `Texto de la página que no entró en la diapositiva:\n${lines.join('\n')}` : ''
}

/** Texto de una diapositiva para pedirle a la IA que la mejore. */
export function slideText(s: Pick<Slide, 'title' | 'body' | 'leftTitle' | 'left' | 'rightTitle' | 'right'>): string {
  return [s.title, s.body, s.leftTitle, s.left, s.rightTitle, s.right].map((x) => x.trim()).filter(Boolean).join('\n')
}

/** Texto de varias páginas para la IA, marcando cada página y sin pasar del límite. */
export function pagesText(pages: string[][], firstPage: number, limit = 12_000): { text: string; cut: boolean } {
  let text = ''
  for (let i = 0; i < pages.length; i++) {
    if (!pages[i].length) continue
    const chunk = `[Página ${firstPage + i}]\n${pages[i].join('\n')}\n\n`
    if (text.length + chunk.length > limit) return { text: text.trim(), cut: true }
    text += chunk
  }
  return { text: text.trim(), cut: false }
}
