// Multas en pesos a partir de lo que dice la norma (salarios mínimos diarios o UVB)
// y de los valores del año que el profesor indica en Normativa → Infracciones.
// La aplicación no trae esos valores: cambian cada año y deben salir de la fuente oficial.

export interface FineValues {
  /** Valor en pesos de 1 UVB. 0 = sin indicar. */
  uvb: number
  /** Valor en pesos de 1 salario mínimo legal diario. 0 = sin indicar. */
  smldv: number
}

export interface FineSource {
  uvb: number | null
  smldv: number | null
}

/** Multa en pesos, o null si faltan los valores para calcularla. La UVB, si la hay, manda. */
export function finePesos(f: FineSource, v: FineValues): number | null {
  if (f.uvb != null && v.uvb > 0) return Math.round(f.uvb * v.uvb)
  if (f.smldv != null && v.smldv > 0) return Math.round(f.smldv * v.smldv)
  return null
}

const num = (n: number) => n.toLocaleString('es-CO', { maximumFractionDigits: 2 })

/** «$ 633.111». */
export function formatPesos(n: number): string {
  return `$ ${Math.round(n).toLocaleString('es-CO')}`
}

/** «52,28 UVB • 15 SMLDV». */
export function fineUnits(f: FineSource): string {
  return [f.uvb != null ? `${num(f.uvb)} UVB` : '', f.smldv != null ? `${num(f.smldv)} SMLDV` : ''].filter(Boolean).join(' • ')
}

/** Lee un número escrito por el profesor: «12.110», «12110,5», «52,28». */
export function parseAmount(s: string): number | null {
  const t = s.trim().replace(/\s|\$/g, '')
  if (!t) return null
  const m = t.match(/^(\d+(?:[.,]\d+)*)$/)
  if (!m) return null
  const last = Math.max(t.lastIndexOf(','), t.lastIndexOf('.'))
  const decimals = last >= 0 ? t.length - last - 1 : 0
  // Con 3 cifras después del último separador, es separador de miles.
  const n = last >= 0 && decimals !== 3 ? Number(`${t.slice(0, last).replace(/[.,]/g, '')}.${t.slice(last + 1)}`) : Number(t.replace(/[.,]/g, ''))
  return Number.isFinite(n) ? n : null
}
