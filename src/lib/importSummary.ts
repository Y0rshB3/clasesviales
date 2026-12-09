// Lo que pasó al traer de nuevo un documento que ya estaba: «3 secciones nuevas,
// 2 actualizadas y 146 quedaron igual.»
import type { ImportReport } from '@shared/types'

/** `noun`: singular y plural («sección», «secciones»). El género sale de la última letra del plural. */
export function importSummary(r: Pick<ImportReport, 'added' | 'updated' | 'unchanged'>, noun: [string, string] | string[]): string {
  const fem = noun[0].endsWith('a') || noun[0].endsWith('ión')
  const n = (count: number) => `${count} ${count === 1 ? noun[0] : noun[1]}`
  const parts: string[] = []
  if (r.added) parts.push(`${n(r.added)} ${r.added === 1 ? (fem ? 'nueva' : 'nuevo') : fem ? 'nuevas' : 'nuevos'}`)
  if (r.updated) parts.push(`${parts.length ? r.updated : n(r.updated)} ${r.updated === 1 ? (fem ? 'actualizada' : 'actualizado') : fem ? 'actualizadas' : 'actualizados'}`)
  if (r.unchanged) parts.push(`${parts.length ? r.unchanged : n(r.unchanged)} ${r.unchanged === 1 ? 'quedó' : 'quedaron'} igual`)
  if (!parts.length) return 'No había nada que guardar.'
  const last = parts.pop()!
  const text = parts.length ? `${parts.join(', ')} y ${last}` : last
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`
}
