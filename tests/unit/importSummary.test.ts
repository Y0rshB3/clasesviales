import { describe, expect, it } from 'vitest'
import { importSummary } from '@/lib/importSummary'

const sections = ['sección', 'secciones']
const articles = ['artículo', 'artículos']

describe('importSummary', () => {
  it('cuenta lo nuevo, lo actualizado y lo que quedó igual', () => {
    expect(importSummary({ added: 3, updated: 2, unchanged: 146 }, sections)).toBe('3 secciones nuevas, 2 actualizadas y 146 quedaron igual.')
    expect(importSummary({ added: 1, updated: 1, unchanged: 1 }, articles)).toBe('1 artículo nuevo, 1 actualizado y 1 quedó igual.')
  })

  it('omite lo que no pasó', () => {
    expect(importSummary({ added: 0, updated: 0, unchanged: 11 }, sections)).toBe('11 secciones quedaron igual.')
    expect(importSummary({ added: 0, updated: 2, unchanged: 5 }, articles)).toBe('2 artículos actualizados y 5 quedaron igual.')
    expect(importSummary({ added: 4, updated: 0, unchanged: 0 }, sections)).toBe('4 secciones nuevas.')
    expect(importSummary({ added: 0, updated: 0, unchanged: 0 }, sections)).toBe('No había nada que guardar.')
  })
})
