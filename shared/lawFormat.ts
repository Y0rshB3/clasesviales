// Cómo se ve un artículo: el texto inicial, los numerales («1.», «a)») como bloques
// y los parágrafos aparte. Se usa en Normativa y en el proyector.

export type LawBlockKind = 'item' | 'paragraph' | 'text'
export interface LawBlock {
  kind: LawBlockKind
  text: string
}
export interface LawParts {
  intro: string[]
  blocks: LawBlock[]
}

const ITEM = /^(\d{1,3}(\.\d{1,2})*[.)º°]?|[a-zñ][.)]|[ivxlc]{1,6}[.)]|[-•·–])\s+\S/i
const PARAGRAPH = /^par[áa]grafo\b/i

export function lawParts(text: string): LawParts {
  const intro: string[] = []
  const blocks: LawBlock[] = []
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    if (!line) continue
    if (PARAGRAPH.test(line)) blocks.push({ kind: 'paragraph', text: line })
    else if (ITEM.test(line)) blocks.push({ kind: 'item', text: line })
    else if (!blocks.length) intro.push(line)
    else blocks.push({ kind: 'text', text: line })
  }
  return { intro, blocks }
}

/** «Artículo 12», «Sección 1.2.1», «Capítulo 3» o vacío (término del glosario de una guía). */
export function articleLabel(a: { number: string; sourceKind?: 'law' | 'guide' }, short = false): string {
  if (!a.number) return ''
  if (a.sourceKind === 'guide') return a.number.includes('.') ? `Sección ${a.number}` : `Capítulo ${a.number}`
  return short ? `Art. ${a.number}` : `Artículo ${a.number}`
}

/** Nombre corto para listas: «Art. 12 · Título», «Sección 1.2.1 · Título» o el título. */
export function articleName(a: { number: string; title: string; sourceKind?: 'law' | 'guide' }): string {
  return [articleLabel(a, true), a.title].filter(Boolean).join(' · ')
}

/** Notas de cómo se actualizó (una por línea). */
export function modificationLines(text: string | string[] | null | undefined): string[] {
  const list = Array.isArray(text) ? text : (text ?? '').split(/\r?\n/)
  return list.map((l) => l.trim()).filter(Boolean)
}
