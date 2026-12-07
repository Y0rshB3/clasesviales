import { describe, expect, it } from 'vitest'
import { mailUrl, suggestionsMessage, whatsappNumber, whatsappUrl } from '../../src/lib/suggestions'

describe('sugerencias para enviar', () => {
  const list = [
    { id: 'a', kind: 'idea' as const, text: 'Poder imprimir el examen.', appVersion: '1.0.0', createdAt: Date.UTC(2026, 11, 2, 15), sentAt: null },
    { id: 'b', kind: 'problem' as const, text: 'El video no sonó.', appVersion: '1.0.0', createdAt: Date.UTC(2026, 11, 3, 15), sentAt: null },
  ]

  it('un solo mensaje con la versión y cada sugerencia', () => {
    const m = suggestionsMessage(list, '1.0.0')
    expect(m.split('\n')[0]).toBe('Sugerencias para Aula Digital (versión 1.0.0)')
    expect(m).toContain('1. Una idea (')
    expect(m).toContain('): Poder imprimir el examen.')
    expect(m).toContain('2. Algo no funciona (')
  })

  it('WhatsApp con el indicativo de Colombia y el texto codificado', () => {
    expect(whatsappNumber('300 123 4567')).toBe('573001234567')
    expect(whatsappNumber('+57 300 123 4567')).toBe('573001234567')
    expect(whatsappNumber('')).toBe('')
    expect(whatsappUrl('573001234567', 'Hola & chao')).toBe('https://wa.me/573001234567?text=Hola%20%26%20chao')
    expect(mailUrl('soporte@ejemplo.com', 'Hola')).toBe('mailto:soporte@ejemplo.com?subject=Sugerencias%20para%20Aula%20Digital&body=Hola')
  })
})
