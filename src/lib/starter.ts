// Carga inicial: el manual oficial de conducción que viene con la aplicación (ADR-30).
// La primera vez que se abre Aula Digital, el PDF (sin cambios) se copia a Materiales y se
// separa por las secciones y los temas de su índice, igual que con «Traer artículos → Desde
// un PDF». Se hace una sola vez, en segundo plano, y nunca en la demostración.
import { reactive } from 'vue'
import type { ArticleDraft, ImportTarget, StarterManual } from '@shared/types'
import { extractDocumentText } from '@shared/pdf'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'

export type StarterPhase = 'idle' | 'reading' | 'saving' | 'done' | 'failed'

/** Cómo va la carga inicial (lo miran Inicio y Normativa). */
export const starter = reactive({
  phase: 'idle' as StarterPhase,
  /** Página que se está leyendo, de cuántas. */
  page: 0,
  pages: 0,
  /** Nombre del manual. */
  name: '',
  /** La guía que quedó en Normativa. */
  sourceId: '',
  /** Cuántas secciones y términos quedaron. */
  count: 0,
})

/** Un manual tiene decenas de secciones. Con menos, el PDF no se leyó bien y no se guarda a medias. */
export const MIN_SECTIONS = 5

/** La guía que se crea en Normativa: queda «pendiente de validación», como todo lo traído. */
export function starterTarget(manual: StarterManual, today: string): ImportTarget {
  return {
    sourceId: null,
    newSource: {
      name: manual.name,
      issuer: manual.issuer,
      url: manual.url,
      consultedAt: today,
      notes: manual.notes,
      validationStatus: 'pending',
      kind: 'guide',
      resourceId: manual.resourceId,
    },
  }
}

/** «Leyendo el manual… página 12 de 129», para Inicio. */
export function starterProgress(s: { phase: StarterPhase; page: number; pages: number }): string {
  if (s.phase === 'reading') return s.pages ? `Leyendo el manual… página ${s.page} de ${s.pages}` : 'Abriendo el manual…'
  if (s.phase === 'saving') return 'Guardando las secciones por temas…'
  return ''
}

let running: Promise<void> | null = null

/** Hace la carga inicial si falta. Se puede llamar varias veces: solo trabaja una. */
export function loadStarterManual(): Promise<void> {
  running ??= run()
  return running
}

async function run() {
  const ui = useUi()
  try {
    const manual = await api.starter.manual()
    if (!manual) return
    starter.name = manual.name
    starter.phase = 'reading'
    const text = await extractDocumentText(manual.resourceId, (page, pages) => {
      starter.page = page
      starter.pages = pages
    })
    const sections: ArticleDraft[] = await api.legal.parseSections(text)
    if (sections.length < MIN_SECTIONS) throw new Error('El manual no se pudo separar por secciones.')
    starter.phase = 'saving'
    const report = await api.legal.importArticles(starterTarget(manual, new Date().toISOString().slice(0, 10)), sections)
    await ui.updateSettings({ starterDone: true })
    starter.sourceId = report.sourceId
    starter.count = report.count
    starter.phase = 'done'
  } catch (e) {
    // No es grave: el profesor puede traerlo desde Normativa. Se intenta de nuevo al abrir la aplicación.
    console.warn('Carga inicial:', e)
    starter.phase = 'failed'
  }
}
