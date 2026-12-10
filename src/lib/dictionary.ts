// El manual como diccionario: sus entradas por temas, un adelanto del texto y de qué
// página del PDF sale cada una. Lo usan Normativa, «Agregar a la clase» y «Usar en una clase».

export interface TopicEntry {
  category: string
  page: number | null
}

export interface Topic<T extends TopicEntry> {
  category: string
  items: T[]
}

/** Entradas agrupadas por tema, en el orden del documento (los temas son los títulos del índice). */
export function byTopic<T extends TopicEntry>(articles: T[]): Topic<T>[] {
  const out: Topic<T>[] = []
  for (const a of articles) {
    const last = out[out.length - 1]
    if (last && last.category === a.category) last.items.push(a)
    else out.push({ category: a.category, items: [a] })
  }
  return out
}

/** Clave de un tema dentro de su lista (dos temas pueden llamarse igual). */
export function topicKey(t: Topic<TopicEntry & { id: string }>): string {
  return `${t.category}\u0000${t.items[0]?.id ?? ''}`
}

/** Las primeras palabras del texto, para reconocer la entrada sin abrirla. */
export function excerpt(text: string, max = 150): string {
  const flat = text.replace(/\s+/g, ' ').trim()
  if (flat.length <= max) return flat
  const cut = flat.slice(0, max)
  const space = cut.lastIndexOf(' ')
  return `${(space > max * 0.6 ? cut.slice(0, space) : cut).replace(/[\s,;:.]+$/, '')}…`
}

/** Sin tildes ni mayúsculas, letra por letra, recordando a qué letra del texto corresponde cada una. */
function foldWithMap(text: string): { folded: string; map: number[] } {
  let folded = ''
  const map: number[] = []
  for (let i = 0; i < text.length; i++) {
    const f = text[i].normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
    for (const ch of f) {
      folded += ch
      map.push(i)
    }
  }
  return { folded, map }
}

export interface MatchExcerpt {
  before: string
  match: string
  after: string
}

/**
 * El trozo del texto donde aparece lo que se buscó (sin importar tildes ni mayúsculas), para
 * mostrarlo como en un diccionario. `null` si no aparece en el texto (estará en el título).
 */
export function matchExcerpt(text: string, query: string, max = 170): MatchExcerpt | null {
  const flat = text.replace(/\s+/g, ' ').trim()
  const q = foldWithMap(query.replace(/\s+/g, ' ').trim()).folded
  if (!q) return null
  const { folded, map } = foldWithMap(flat)
  const at = folded.indexOf(q)
  if (at < 0) return null
  const start = map[at]
  const end = map[at + q.length - 1] + 1
  // Un poco de lo que va antes, desde el comienzo de una palabra.
  const lead = Math.min(60, Math.floor(max / 3))
  let from = Math.max(0, start - lead)
  if (from > 0) {
    const space = flat.indexOf(' ', from)
    from = space >= 0 && space < start ? space + 1 : start
  }
  const room = Math.max(20, max - (start - from) - (end - start))
  let to = Math.min(flat.length, end + room)
  if (to < flat.length) {
    const space = flat.lastIndexOf(' ', to)
    if (space > end) to = space
  }
  return {
    before: `${from > 0 ? '…' : ''}${flat.slice(from, start)}`,
    match: flat.slice(start, end),
    after: `${flat.slice(end, to).replace(/[\s,;:]+$/, '')}${to < flat.length ? '…' : ''}`,
  }
}

/** De qué páginas del PDF sale: «pág. 57», «págs. 40 a 52» o nada si no se sabe. */
export function pagesLabel(items: { page: number | null }[]): string {
  const pages = items.map((i) => i.page).filter((p): p is number => typeof p === 'number' && p > 0)
  if (!pages.length) return ''
  const from = Math.min(...pages)
  const to = Math.max(...pages)
  return from === to ? `pág. ${from}` : `págs. ${from} a ${to}`
}

/**
 * Cuántas son y cómo se llaman: «6 artículos» en una ley; en un manual, «6 secciones» si
 * todas llevan número y «6 entradas» si hay términos del glosario o textos sin número.
 */
export function entriesLabel(items: { number: string; sourceKind?: 'law' | 'guide' }[]): string {
  const n = items.length
  if (items[0]?.sourceKind !== 'guide') return n === 1 ? '1 artículo' : `${n} artículos`
  if (items.every((i) => i.number)) return n === 1 ? '1 sección' : `${n} secciones`
  return n === 1 ? '1 entrada' : `${n} entradas`
}

/** De dónde sale una entrada: «Manual de conducción · pág. 57». */
export function originLabel(a: { sourceName: string; page: number | null }): string {
  return a.page ? `${a.sourceName} · pág. ${a.page}` : a.sourceName
}

/** La parte de la clase donde va mejor un tema: la primera de «Tema»; si no, la primera que no sea pausa. */
export function defaultBlock<B extends { id: string; kind: string }>(blocks: B[]): B | undefined {
  return blocks.find((b) => b.kind === 'content') ?? blocks.find((b) => b.kind !== 'break') ?? blocks[0]
}
