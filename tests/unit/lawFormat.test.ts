import { describe, expect, it } from 'vitest'
import { lawParts, modificationLines, articleLabel, articleName } from '../../shared/lawFormat'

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

describe('nombre de un artículo o una sección', () => {
  it('ley: «Artículo 12» o «Art. 12»', () => {
    expect(articleLabel({ number: '12', sourceKind: 'law' })).toBe('Artículo 12')
    expect(articleLabel({ number: '2.2.1.1', sourceKind: 'law' }, true)).toBe('Art. 2.2.1.1')
    expect(articleName({ number: '12', title: 'Objeto', sourceKind: 'law' })).toBe('Art. 12 · Objeto')
  })

  it('guía: «Sección 1.2.1», «Capítulo 3» y el glosario solo con su título', () => {
    expect(articleLabel({ number: '1.2.1', sourceKind: 'guide' })).toBe('Sección 1.2.1')
    expect(articleLabel({ number: '3', sourceKind: 'guide' })).toBe('Capítulo 3')
    expect(articleName({ number: '', title: 'Berma', sourceKind: 'guide' })).toBe('Berma')
    expect(articleName({ number: '2.1', title: 'Velocidad', sourceKind: 'guide' })).toBe('Sección 2.1 · Velocidad')
  })
})
