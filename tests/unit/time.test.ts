import { describe, expect, it } from 'vitest'
import { classMinutes, computePace, formatClock, formatMinutes, paceLabel, toHoursMinutes } from '../../shared/time'

const base = { startedAt: 0, targetMinutes: 90, plannedMinutes: [10, 25, 10, 5, 20, 15, 5], showing: true }
const min = (m: number) => m * 60_000

describe('reloj de clase', () => {
  it('formatea horas y minutos', () => {
    expect(formatClock(min(37) + 5000)).toBe('37:05')
    expect(formatClock(min(90))).toBe('1:30:00')
    expect(formatMinutes(90)).toBe('1 h 30 min')
    expect(formatMinutes(45)).toBe('45 min')
  })

  it('a tiempo dentro del bloque previsto', () => {
    const p = computePace({ ...base, now: min(20), currentBlock: 1 })
    expect(p.status).toBe('on_time')
    expect(paceLabel(p)).toBe('A tiempo')
  })

  it('atrasado cuando pasó el final previsto del bloque actual', () => {
    // Bloque 1 termina en el minuto 35; van 41.
    const p = computePace({ ...base, now: min(41), currentBlock: 1 })
    expect(p.status).toBe('late')
    expect(p.deltaMin).toBe(6)
    expect(paceLabel(p)).toBe('Vas 6 min atrasado')
  })

  it('adelantado cuando aún no llega el inicio previsto', () => {
    // Bloque 4 empieza en el minuto 50; van 44.
    const p = computePace({ ...base, now: min(44), currentBlock: 4 })
    expect(p.status).toBe('early')
    expect(paceLabel(p)).toBe('Vas 6 min adelantado')
  })

  it('avisa cuando quedan 10 minutos y faltan partes', () => {
    const p = computePace({ ...base, now: min(81), currentBlock: 4 })
    expect(p.warning).toBe('Quedan 9 minutos de clase y faltan 2 partes.')
    const done = computePace({ ...base, now: min(91), currentBlock: 6 })
    expect(done.warning).toContain('Se cumplió')
  })

  it('sin empezar no hay avisos', () => {
    const p = computePace({ ...base, now: min(95), currentBlock: 0, showing: false })
    expect(p.status).toBe('not_started')
    expect(p.warning).toBeNull()
  })
})

describe('duración de la clase', () => {
  it('pasa de minutos a horas y minutos, y vuelve', () => {
    expect(toHoursMinutes(105)).toEqual({ h: 1, m: 45 })
    expect(toHoursMinutes(45)).toEqual({ h: 0, m: 45 })
    expect(classMinutes(1, 45)).toBe(105)
    expect(classMinutes(2, 0)).toBe(120)
  })

  it('respeta el mínimo y el máximo', () => {
    expect(classMinutes(0, 5)).toBe(10)
    expect(classMinutes(0, 0)).toBe(10)
    expect(classMinutes(9, 0)).toBe(6 * 60 + 55)
  })
})
