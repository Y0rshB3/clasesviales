// Cálculos de tiempo de la clase (reloj, ritmo y avisos). Lógica pura, con tests.

/** 1:05:09 o 05:09 */
export function formatClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = total % 60
  const mm = String(m).padStart(2, '0')
  const ss = String(s).padStart(2, '0')
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`
}

/** "1 h 30 min", "45 min" */
export function formatMinutes(min: number): string {
  const m = Math.round(min)
  if (m < 60) return `${m} min`
  const h = Math.floor(m / 60)
  const r = m % 60
  return r === 0 ? `${h} h` : `${h} h ${r} min`
}

/** Duración mínima y máxima de una clase (minutos). */
export const CLASS_MIN_MINUTES = 10
export const CLASS_MAX_MINUTES = 6 * 60 + 55

/** 105 → { h: 1, m: 45 } */
export function toHoursMinutes(total: number): { h: number; m: number } {
  const t = Math.max(0, Math.round(total))
  return { h: Math.floor(t / 60), m: t % 60 }
}

/** Horas y minutos elegidos → minutos de la clase, dentro de los límites. */
export function classMinutes(h: number, m: number): number {
  const total = Math.round(h) * 60 + Math.round(m)
  return Math.min(CLASS_MAX_MINUTES, Math.max(CLASS_MIN_MINUTES, total))
}

export type PaceStatus = 'not_started' | 'on_time' | 'late' | 'early'

export interface Pace {
  elapsedMs: number
  targetMs: number
  remainingMs: number
  /** Minutos de atraso (+) o adelanto (−) respecto al plan del bloque actual. */
  deltaMin: number
  status: PaceStatus
  /** Partes que faltan después de la actual. */
  remainingBlocks: number
  /** Aviso de tiempo (solo para Mi pantalla). */
  warning: string | null
}

export interface PaceInput {
  startedAt: number
  now: number
  targetMinutes: number
  plannedMinutes: number[]
  currentBlock: number
  showing: boolean
}

/**
 * Compara el tiempo transcurrido con el plan:
 * - atrasado si ya pasó el final previsto del bloque actual;
 * - adelantado si todavía no llega el inicio previsto del bloque actual.
 */
export function computePace(p: PaceInput): Pace {
  const elapsedMs = Math.max(0, p.now - p.startedAt)
  const targetMs = p.targetMinutes * 60_000
  const remainingMs = targetMs - elapsedMs
  const before = p.plannedMinutes.slice(0, p.currentBlock).reduce((a, b) => a + b, 0)
  const current = p.plannedMinutes[p.currentBlock] ?? 0
  const elapsedMin = elapsedMs / 60_000
  let deltaMin = 0
  if (elapsedMin > before + current) deltaMin = elapsedMin - (before + current)
  else if (elapsedMin < before) deltaMin = elapsedMin - before
  const rounded = Math.round(deltaMin)
  const status: PaceStatus = !p.showing ? 'not_started' : rounded >= 2 ? 'late' : rounded <= -2 ? 'early' : 'on_time'
  const remainingBlocks = Math.max(0, p.plannedMinutes.length - p.currentBlock - 1)
  let warning: string | null = null
  if (p.showing) {
    const remMin = Math.ceil(remainingMs / 60_000)
    if (remainingMs <= 0) warning = 'Se cumplió la hora prevista de la clase.'
    else if (remMin <= 10 && remainingBlocks > 0)
      warning = `Quedan ${remMin} minutos de clase y faltan ${remainingBlocks} ${remainingBlocks === 1 ? 'parte' : 'partes'}.`
    else if (remMin <= 5) warning = `Quedan ${remMin} minutos de clase.`
  }
  return { elapsedMs, targetMs, remainingMs, deltaMin: rounded, status, remainingBlocks, warning }
}

export function paceLabel(p: Pace): string {
  switch (p.status) {
    case 'not_started':
      return 'Sin empezar'
    case 'on_time':
      return 'A tiempo'
    case 'late':
      return `Vas ${p.deltaMin} min atrasado`
    case 'early':
      return `Vas ${-p.deltaMin} min adelantado`
  }
}
