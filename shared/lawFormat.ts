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

/** Notas de cómo se actualizó (una por línea). */
export function modificationLines(text: string | string[] | null | undefined): string[] {
  const list = Array.isArray(text) ? text : (text ?? '').split(/\r?\n/)
  return list.map((l) => l.trim()).filter(Boolean)
}
