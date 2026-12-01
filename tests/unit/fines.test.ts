import { describe, expect, it } from 'vitest'
import { finePesos, fineUnits, formatPesos, parseAmount } from '../../src/lib/fines'

describe('multas', () => {
  it('calcula en pesos con la UVB o, si no, con el salario mínimo diario', () => {
    expect(finePesos({ uvb: 52.28, smldv: 15 }, { uvb: 12110, smldv: 40000 })).toBe(633111)
    expect(finePesos({ uvb: null, smldv: 15 }, { uvb: 12110, smldv: 40000 })).toBe(600000)
    expect(finePesos({ uvb: 52.28, smldv: 15 }, { uvb: 0, smldv: 40000 })).toBe(600000)
    expect(finePesos({ uvb: 52.28, smldv: null }, { uvb: 0, smldv: 40000 }), 'sin valores, no se inventa').toBeNull()
  })

  it('muestra los valores como en los códigos de consulta', () => {
    expect(formatPesos(633111)).toBe('$ 633.111')
    expect(fineUnits({ uvb: 52.28, smldv: 15 })).toBe('52,28 UVB • 15 SMLDV')
    expect(fineUnits({ uvb: null, smldv: 4 })).toBe('4 SMLDV')
  })

  it('entiende los números como los escribe el profesor', () => {
    expect(parseAmount('12.110')).toBe(12110)
    expect(parseAmount('$ 1.423.500')).toBe(1423500)
    expect(parseAmount('52,28')).toBe(52.28)
    expect(parseAmount('47450,5')).toBe(47450.5)
    expect(parseAmount('')).toBeNull()
    expect(parseAmount('doce')).toBeNull()
  })
})
