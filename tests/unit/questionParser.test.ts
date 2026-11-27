import { describe, expect, it } from 'vitest'
import { parsePastedQuestions, parseQuestionsCsv, parseCsv, CSV_TEMPLATE } from '../../src/lib/questionParser'

describe('pegar preguntas desde Word', () => {
  it('lee varias preguntas con la correcta marcada con *', () => {
    const qs = parsePastedQuestions(`1. ¿Primera pregunta?
a) Uno
*b) Dos
c) Tres
Explicación: porque sí

2) ¿Segunda
pregunta en dos líneas?
A. Sí
B. No *`)
    expect(qs).toHaveLength(2)
    expect(qs[0].errors).toEqual([])
    expect(qs[0].text).toBe('¿Primera pregunta?')
    expect(qs[0].input?.options.map((o) => o.isCorrect)).toEqual([false, true, false])
    expect(qs[0].input?.explanation).toBe('porque sí')
    expect(qs[1].text).toBe('¿Segunda pregunta en dos líneas?')
    expect(qs[1].input?.options[1].isCorrect).toBe(true)
    expect(qs[1].input?.origin).toBe('pasted')
  })

  it('separa preguntas aunque no haya línea en blanco', () => {
    const qs = parsePastedQuestions(`¿Uno?\na) x\n*b) y\n¿Dos?\n*a) p\nb) q`)
    expect(qs.map((q) => q.text)).toEqual(['¿Uno?', '¿Dos?'])
    expect(qs.every((q) => q.errors.length === 0)).toBe(true)
  })

  it('acepta "Respuesta: c" en lugar del asterisco', () => {
    const [q] = parsePastedQuestions(`¿Cuál?\na) uno\nb) dos\nc) tres\nRespuesta: c`)
    expect(q.input?.options[2].isCorrect).toBe(true)
  })

  it('detecta Verdadero/Falso', () => {
    const [q] = parsePastedQuestions(`El casco es obligatorio\n*a) Verdadero\nb) Falso`)
    expect(q.input?.kind).toBe('true_false')
  })

  it('explica los errores en español', () => {
    const qs = parsePastedQuestions(`¿Sin correcta?\na) uno\nb) dos\n\n¿Dos correctas?\n*a) uno\n*b) dos\n\n¿Sin opciones?`)
    expect(qs[0].errors[0]).toContain('asterisco')
    expect(qs[1].errors[0]).toContain('más de una')
    expect(qs[2].errors[0]).toContain('al menos 2')
    expect(qs.every((q) => q.input === null)).toBe(true)
  })
})

describe('importar CSV de Excel', () => {
  it('lee la plantilla con separador ; y comillas', () => {
    const qs = parseQuestionsCsv(CSV_TEMPLATE)
    expect(qs).toHaveLength(1)
    expect(qs[0].errors).toEqual([])
    expect(qs[0].input?.options[1].isCorrect).toBe(true)
    expect(qs[0].input?.category).toBe('Categoría opcional')
  })

  it('acepta la correcta por número o por texto', () => {
    const csv = 'Pregunta,Opción A,Opción B,Correcta\n"¿Uno, dos?",x,y,2\n¿Tres?,p,q,p\n'
    const qs = parseQuestionsCsv(csv)
    expect(qs[0].text).toBe('¿Uno, dos?')
    expect(qs[0].input?.options[1].isCorrect).toBe(true)
    expect(qs[1].input?.options[0].isCorrect).toBe(true)
  })

  it('maneja comillas dobles escapadas y saltos de línea', () => {
    expect(parseCsv('a;b\n"x ""y""";"línea\ndos"\n')).toEqual([
      ['a', 'b'],
      ['x "y"', 'línea\ndos'],
    ])
  })

  it('avisa si faltan columnas', () => {
    const qs = parseQuestionsCsv('Nombre;Edad\nAna;20')
    expect(qs[0].errors[0]).toContain('plantilla')
  })
})
