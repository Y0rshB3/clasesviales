import { describe, expect, it } from 'vitest'
import { MIN_SECTIONS, starterProgress, starterTarget } from '@/lib/starter'
import { firstSteps } from '@/lib/firstSteps'

const manual = {
  resourceId: 'r1',
  name: 'Manual de referencia para la conducción de vehículos',
  issuer: 'Ministerio de Transporte y Agencia Nacional de Seguridad Vial (ANSV)',
  url: '',
  notes: 'Edición 2026. Copia sin cambios del PDF oficial.',
}

describe('carga inicial: el manual que viene con la aplicación', () => {
  it('queda como guía de estudio nueva, con su PDF, de quién es y pendiente de validación', () => {
    const t = starterTarget(manual, '2026-12-10')
    expect(t.sourceId).toBeNull()
    expect(t.newSource).toEqual({
      name: manual.name,
      issuer: manual.issuer,
      url: '',
      consultedAt: '2026-12-10',
      notes: manual.notes,
      validationStatus: 'pending',
      kind: 'guide',
      resourceId: 'r1',
    })
  })

  it('dice cómo va mientras lee y guarda, y nada cuando no está trabajando', () => {
    expect(starterProgress({ phase: 'reading', page: 0, pages: 0 })).toBe('Abriendo el manual…')
    expect(starterProgress({ phase: 'reading', page: 12, pages: 129 })).toBe('Leyendo el manual… página 12 de 129')
    expect(starterProgress({ phase: 'saving', page: 129, pages: 129 })).toBe('Guardando las secciones por temas…')
    for (const phase of ['idle', 'done', 'failed'] as const) expect(starterProgress({ phase, page: 3, pages: 9 })).toBe('')
    // Un PDF que no se leyó como manual (casi sin secciones) no se guarda a medias.
    expect(MIN_SECTIONS).toBeGreaterThan(1)
  })

  it('«Para empezar» no manda a descargar el manual cuando la aplicación ya lo trae', () => {
    const empty = { guideCount: 0, classCount: 0, questionCount: 0, draftQuestionCount: 0, recentSessions: [] }
    const [own] = firstSteps(empty)
    expect(own.hint).toContain('Descargue el PDF')
    const [included] = firstSteps(empty, { manualIncluded: true })
    expect(included.id).toBe('manual')
    expect(included.done).toBe(false)
    expect(included.hint).toContain('ya lo trae')
    expect(included.hint).not.toContain('Descargue')
    // Con el manual ya en Normativa, el paso está listo en los dos casos.
    expect(firstSteps({ ...empty, guideCount: 1 }, { manualIncluded: true })[0].done).toBe(true)
  })
})
