import { describe, expect, it } from 'vitest'
import { cleanPages, pagesText, pageToSlide, slideText } from '../../src/lib/pageSlides'

const pages = [
  ['Aula Digital', '1 / 4', 'Señalización vial', 'Módulo: Normas de tránsito', 'Clase 3', 'Material de ejemplo'],
  ['Normas de tránsito · Señalización vial 2 / 4', 'Tipos de señales', '• Reglamentarias: indican', 'obligaciones o prohibiciones', '• Preventivas', 'Material de ejemplo'],
  ['Normas de tránsito · Señalización vial 3 / 4', 'Señales preventivas', 'Forma de rombo', 'Material de ejemplo'],
  ['Normas de tránsito · Señalización vial 4 / 4', 'Página 4', 'Material de ejemplo'],
]

describe('páginas → diapositivas', () => {
  it('quita encabezados, pies repetidos y números de página', () => {
    const c = cleanPages(pages)
    expect(c[0]).toEqual(['Aula Digital', 'Señalización vial', 'Módulo: Normas de tránsito', 'Clase 3'])
    expect(c[1]).toEqual(['Tipos de señales', '• Reglamentarias: indican', 'obligaciones o prohibiciones', '• Preventivas'])
    // Una página sin contenido propio queda vacía.
    expect(c[3]).toEqual([])
  })

  it('con pocas páginas no da nada por repetido', () => {
    expect(cleanPages([['Uno', 'Pie'], ['Dos', 'Pie']])).toEqual([['Uno', 'Pie'], ['Dos', 'Pie']])
  })

  it('primera página como portada; las demás con título y viñetas', () => {
    const c = cleanPages(pages)
    expect(pageToSlide(c[0], { cover: true })).toEqual({
      layout: 'title',
      title: 'Aula Digital',
      body: 'Señalización vial · Módulo: Normas de tránsito',
      notes: 'Texto de la página que no entró en la diapositiva:\nClase 3',
    })
    // El renglón partido («obligaciones…») se une a su viñeta.
    expect(pageToSlide(c[1], { cover: false })).toEqual({
      layout: 'bullets',
      title: 'Tipos de señales',
      body: '• Reglamentarias: indican obligaciones o prohibiciones\n• Preventivas',
      notes: '',
    })
    expect(pageToSlide(['Una sola idea'], { cover: false })?.layout).toBe('big_text')
    expect(pageToSlide([], { cover: false })).toBeNull()
  })

  it('lo que no entra va a las notas privadas, no se pierde', () => {
    const lines = ['Título', ...Array.from({ length: 9 }, (_, i) => `Idea ${i + 1}.`)]
    const s = pageToSlide(lines, { cover: false })!
    expect(s.body.split('\n')).toHaveLength(6)
    expect(s.notes).toContain('Idea 7.\nIdea 8.\nIdea 9.')
  })

  it('arma el texto para la IA por página y respeta el límite', () => {
    expect(pagesText([['A'], [], ['B']], 5)).toEqual({ text: '[Página 5]\nA\n\n[Página 7]\nB', cut: false })
    const big = pagesText([['x'.repeat(80)], ['y'.repeat(80)]], 1, 100)
    expect(big.cut).toBe(true)
    expect(big.text).not.toContain('y')
    expect(slideText({ title: 'T', body: ' ', leftTitle: 'A', left: 'a', rightTitle: '', right: '' })).toBe('T\nA\na')
  })
})
