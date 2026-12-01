import { describe, expect, it } from 'vitest'
import { lawParts, modificationLines } from '../../shared/lawFormat'

describe('artículos en bloques', () => {
  it('separa el texto inicial, los numerales y los parágrafos', () => {
    const p = lawParts('Está prohibido estacionar en:\n1. Sobre andenes.\n2) En curvas.\na) Literal.\nPARÁGRAFO 1o. Excepción.\nTexto final.')
    expect(p.intro).toEqual(['Está prohibido estacionar en:'])
    expect(p.blocks.map((b) => b.kind)).toEqual(['item', 'item', 'item', 'paragraph', 'text'])
    expect(p.blocks[3].text).toBe('PARÁGRAFO 1o. Excepción.')
  })

  it('un texto sin numerales queda como texto', () => {
    expect(lawParts('Primera oración.\nSegunda oración.')).toEqual({ intro: ['Primera oración.', 'Segunda oración.'], blocks: [] })
    expect(modificationLines('Modificado por la Ley 1 de 2000\n\n Adicionado por la Ley 2 de 2001 ')).toEqual([
      'Modificado por la Ley 1 de 2000',
      'Adicionado por la Ley 2 de 2001',
    ])
  })
})
