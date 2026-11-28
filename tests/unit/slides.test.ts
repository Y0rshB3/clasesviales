import { describe, expect, it } from 'vitest'
import { bulletLines, toPublic } from '../../shared/slides'
import type { Slide } from '../../shared/types'

const slide = (over: Partial<Slide> = {}): Slide => ({
  id: '1',
  layout: 'bullets',
  title: 'Título',
  body: '',
  imageId: null,
  leftTitle: '',
  left: '',
  rightTitle: '',
  right: '',
  notes: 'NOTA PRIVADA',
  pdfId: null,
  pdfPage: 0,
  ...over,
})

describe('diapositivas', () => {
  it('convierte el texto en viñetas limpias', () => {
    expect(bulletLines('- Uno\n\n• Dos\n  3) Tres  \n*  Cuatro')).toEqual(['Uno', 'Dos', 'Tres', 'Cuatro'])
  })

  it('la versión para el proyector no lleva las notas', () => {
    const p = toPublic(slide({ layout: 'compare', imageId: 'img' }), 'dark')
    expect(JSON.stringify(p)).not.toContain('NOTA PRIVADA')
    expect('notes' in p).toBe(false)
    expect(p.imageId).toBeNull()
    expect(toPublic(slide({ layout: 'image_text', imageId: 'img' }), 'blue').imageId).toBe('img')
  })

  it('una página original solo lleva la página, ningún texto', () => {
    const p = toPublic(slide({ layout: 'page', title: 'TEXTO_OCULTO', body: 'OTRO', pdfId: 'pdf1', pdfPage: 0 }), 'blue')
    expect(p).toMatchObject({ layout: 'page', pdfId: 'pdf1', pdfPage: 1, title: '', body: '' })
    expect(JSON.stringify(p)).not.toMatch(/TEXTO_OCULTO|OTRO|NOTA PRIVADA/)
    expect(toPublic(slide({ pdfId: 'pdf1', pdfPage: 3 }), 'blue').pdfId).toBeNull()
  })
})
