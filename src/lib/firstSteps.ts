// «Para empezar»: los pasos de la carga inicial que se ven en Inicio. Cada uno se
// marca solo cuando el profesor ya lo hizo; la lista desaparece cuando están todos.
import type { HomeSummary } from '@shared/types'

export type FirstStepId = 'manual' | 'class' | 'questions' | 'teach'
export interface FirstStep {
  id: FirstStepId
  title: string
  hint: string
  /** Texto del botón mientras falta. */
  action: string
  done: boolean
}

type Counts = Pick<HomeSummary, 'guideCount' | 'classCount' | 'questionCount' | 'draftQuestionCount'> & { recentSessions: unknown[] }

/**
 * `manualIncluded`: esta copia de Aula Digital trae el manual oficial (la carga inicial lo
 * pone sola en Normativa). Si el profesor lo borró, el paso le dice que no hay que descargarlo.
 */
export function firstSteps(home: Counts, opts: { manualIncluded?: boolean } = {}): FirstStep[] {
  const manual = opts.manualIncluded
    ? {
        title: 'El manual oficial de conducción, por temas',
        hint: 'Es la base del examen teórico y Aula Digital ya lo trae. Queda por secciones y temas, listo para proyectar y para sacar preguntas.',
        action: 'Cargar el manual',
      }
    : {
        title: 'Traiga el manual oficial de conducción',
        hint: 'Es la base del examen teórico. Descargue el PDF de la página de la ANSV o del Ministerio de Transporte: queda por secciones, listo para proyectar y para sacar preguntas.',
        action: 'Traer el manual',
      }
  return [
    { id: 'manual', ...manual, done: home.guideCount > 0 },
    {
      id: 'class',
      title: 'Cree su primera clase',
      hint: 'Elija cuánto dura y suelte sus presentaciones, videos y enlaces. Aula Digital reparte el tiempo por partes.',
      action: 'Crear una clase',
      done: home.classCount > 0,
    },
    {
      id: 'questions',
      title: 'Prepare preguntas para sus alumnos',
      hint: 'Péguelas desde Word, escríbalas o sáquelas de una sección del manual. Los alumnos responden con el celular, sin Internet.',
      action: 'Ir a Preguntas',
      done: home.questionCount + home.draftQuestionCount > 0,
    },
    {
      id: 'teach',
      title: 'Dicte la clase con el proyector',
      hint: 'Conecte el proyector, pulse «Iniciar clase» y avance con «Siguiente». Si quiere probar antes, marque «Ensayo».',
      action: 'Iniciar una clase',
      done: home.recentSessions.length > 0,
    },
  ]
}
