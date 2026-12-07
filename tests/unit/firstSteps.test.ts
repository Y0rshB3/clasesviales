import { describe, expect, it } from 'vitest'
import { firstSteps } from '@/lib/firstSteps'

const empty = { guideCount: 0, classCount: 0, questionCount: 0, draftQuestionCount: 0, recentSessions: [] }
const done = (h: Parameters<typeof firstSteps>[0]) => Object.fromEntries(firstSteps(h).map((s) => [s.id, s.done]))

describe('firstSteps', () => {
  it('al comenzar falta todo, en el orden de la carga inicial', () => {
    expect(firstSteps(empty).map((s) => s.id)).toEqual(['manual', 'class', 'questions', 'teach'])
    expect(done(empty)).toEqual({ manual: false, class: false, questions: false, teach: false })
  })

  it('cada paso se marca solo cuando el profesor ya lo hizo', () => {
    expect(done({ ...empty, guideCount: 1 })).toMatchObject({ manual: true, class: false })
    expect(done({ ...empty, classCount: 2 })).toMatchObject({ class: true, questions: false })
    // Las preguntas en borrador (por ejemplo, de la IA) también cuentan: ya empezó.
    expect(done({ ...empty, draftQuestionCount: 3 })).toMatchObject({ questions: true })
    expect(done({ ...empty, questionCount: 1 })).toMatchObject({ questions: true })
    expect(done({ ...empty, recentSessions: [{}] })).toMatchObject({ teach: true, manual: false })
  })
})
