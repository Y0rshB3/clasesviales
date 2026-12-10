import { describe, expect, it } from 'vitest'
import { byTopic, defaultBlock, entriesLabel, excerpt, matchExcerpt, originLabel, pagesLabel, topicKey } from '@/lib/dictionary'

const entry = (id: string, category: string, page: number | null) => ({ id, category, page })

describe('el manual como diccionario', () => {
  it('agrupa las entradas por tema, en el orden del documento', () => {
    const topics = byTopic([entry('a', '1. Normas', 3), entry('b', '1. Normas', 4), entry('c', '2. Conducir', 9), entry('d', '', 12), entry('e', '1. Normas', 20)])
    expect(topics.map((t) => [t.category, t.items.map((i) => i.id)])).toEqual([
      ['1. Normas', ['a', 'b']],
      ['2. Conducir', ['c']],
      ['', ['d']],
      // El mismo nombre más adelante es otro grupo: no se desordena el documento.
      ['1. Normas', ['e']],
    ])
    expect(topicKey(topics[0])).not.toBe(topicKey(topics[3]))
    expect(byTopic([])).toEqual([])
  })

  it('dice de qué páginas del PDF sale', () => {
    expect(pagesLabel([entry('a', '', 57)])).toBe('pág. 57')
    expect(pagesLabel([entry('a', '', 52), entry('b', '', 40), entry('c', '', null)])).toBe('págs. 40 a 52')
    expect(pagesLabel([entry('a', '', 7), entry('b', '', 7)])).toBe('pág. 7')
    // Sin PDF (texto pegado o una página web) no se inventa una página.
    expect(pagesLabel([entry('a', '', null)])).toBe('')
    expect(pagesLabel([])).toBe('')
    expect(originLabel({ sourceName: 'Manual de conducción', page: 57 })).toBe('Manual de conducción · pág. 57')
    expect(originLabel({ sourceName: 'Ley de prueba', page: null })).toBe('Ley de prueba')
  })

  it('muestra un adelanto corto del texto, sin cortar palabras', () => {
    expect(excerpt('  Texto\n\ncorto.  ')).toBe('Texto corto.')
    const long = 'La distancia de seguridad es el espacio que se deja con el vehículo de adelante para poder frenar a tiempo si algo pasa en la vía.'
    const cut = excerpt(long, 60)
    expect(cut.length).toBeLessThanOrEqual(61)
    expect(cut.endsWith('…')).toBe(true)
    expect(long.startsWith(cut.slice(0, -1))).toBe(true)
    expect(long[cut.length - 1]).toBe(' ')
    // Una sola palabra enorme se corta donde toca.
    expect(excerpt('x'.repeat(300), 20)).toBe(`${'x'.repeat(20)}…`)
  })

  it('al buscar muestra el trozo donde aparece la palabra, sin importar tildes ni mayúsculas', () => {
    const text = 'La mayoría de las señales se ponen al lado derecho de la vía.\nLa SEÑAL de pare obliga a detener el vehículo por completo antes de la línea, mirar a los dos lados y seguir solo cuando no venga nadie por la otra vía.'
    const hit = matchExcerpt(text, 'senal  de PARE', 90)!
    expect(hit.match).toBe('SEÑAL de pare')
    expect(hit.before.startsWith('…')).toBe(true)
    expect(hit.before.endsWith('La ')).toBe(true)
    expect(hit.after.startsWith(' obliga a detener')).toBe(true)
    expect(hit.after.endsWith('…')).toBe(true)
    // Lo que se muestra es el texto tal cual, sin cambiarle una letra.
    const shown = `${hit.before.replace(/^…/, '')}${hit.match}${hit.after.replace(/…$/, '')}`
    expect(text.replace(/\s+/g, ' ')).toContain(shown)
    // Al principio del texto no lleva puntos suspensivos, y un texto corto cabe entero.
    expect(matchExcerpt('Acera. Parte de la vía para caminar.', 'ACERA')).toEqual({ before: '', match: 'Acera', after: '. Parte de la vía para caminar.' })
    // Si la palabra solo está en el título, no hay trozo que mostrar.
    expect(matchExcerpt(text, 'glorieta')).toBeNull()
    expect(matchExcerpt(text, '   ')).toBeNull()
  })

  it('cuenta secciones o entradas en un manual y artículos en una ley', () => {
    const g = (number: string) => ({ number, sourceKind: 'guide' as const })
    const l = (number: string) => ({ number, sourceKind: 'law' as const })
    expect(entriesLabel([g('1.1')])).toBe('1 sección')
    expect(entriesLabel([g('1.1'), g('1.2')])).toBe('2 secciones')
    // Un término del glosario no lleva número: no es una «sección».
    expect(entriesLabel([g('')])).toBe('1 entrada')
    expect(entriesLabel([g('1.1'), g(''), g('')])).toBe('3 entradas')
    expect(entriesLabel([l('12')])).toBe('1 artículo')
    expect(entriesLabel([l('12'), l('13')])).toBe('2 artículos')
  })

  it('propone la parte de la clase donde va un tema', () => {
    const b = (id: string, kind: string) => ({ id, kind })
    expect(defaultBlock([b('1', 'intro'), b('2', 'content'), b('3', 'content')])?.id).toBe('2')
    expect(defaultBlock([b('1', 'break'), b('2', 'quiz')])?.id).toBe('2')
    expect(defaultBlock([b('1', 'break')])?.id).toBe('1')
    expect(defaultBlock([])).toBeUndefined()
  })
})
