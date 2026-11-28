// Convierte texto pegado desde Word (o un CSV de Excel) en preguntas.
//
// Formato de texto:
//   ¿Qué indica…?
//   a) Opción
//   *b) Opción correcta      ← el asterisco marca la correcta (al inicio o al final)
//   c) Opción
//   Explicación: (opcional)
//   Categoría: (opcional)
// Las preguntas se separan con una línea en blanco (o empiezan al aparecer
// texto nuevo después de las opciones).
import type { QuestionInput } from '@shared/types'

export interface ParsedQuestion {
  /** Número de pregunta (1, 2, …) para los mensajes. */
  index: number
  text: string
  options: { text: string; correct: boolean }[]
  explanation: string
  category: string
  errors: string[]
  input: QuestionInput | null
}

const OPTION_RE = /^\s*(\*|✓|✔)?\s*([a-fA-F])\s*[).:\-–]\s*(.+?)\s*(\*|✓|✔|\((?:correcta|correct)\))?\s*$/i
const NUMBER_RE = /^\s*(?:pregunta\s*)?\d{1,3}\s*[).:\-–]\s+/i
const LABELED_RE = /^\s*(explicaci[oó]n|categor[ií]a|respuesta(?:\s+correcta)?)\s*:\s*(.*)$/i

function strip(s: string): string {
  return s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase().trim()
}

function finalize(q: Omit<ParsedQuestion, 'errors' | 'input'>, answerLetter: string | null): ParsedQuestion {
  const errors: string[] = []
  const options = q.options.map((o) => ({ ...o }))
  if (answerLetter) {
    const idx = answerLetter.toLowerCase().charCodeAt(0) - 97
    if (idx >= 0 && idx < options.length) options.forEach((o, i) => (o.correct = i === idx))
    else errors.push(`La respuesta «${answerLetter}» no corresponde a ninguna opción.`)
  }
  const text = q.text.replace(NUMBER_RE, '').trim()
  if (!text) errors.push('Falta el texto de la pregunta.')
  if (options.length < 2) errors.push('Necesita al menos 2 opciones (a, b, …).')
  if (options.length > 6) errors.push('Puede tener como máximo 6 opciones.')
  const correct = options.filter((o) => o.correct).length
  if (options.length >= 2 && correct === 0) errors.push('Falta marcar la respuesta correcta con un asterisco (*).')
  if (correct > 1) errors.push('Hay más de una respuesta marcada como correcta.')
  const isTrueFalse =
    options.length === 2 && strip(options[0].text) === 'verdadero' && strip(options[1].text) === 'falso'
  const input: QuestionInput | null = errors.length
    ? null
    : {
        kind: isTrueFalse ? 'true_false' : 'single',
        text,
        explanation: q.explanation.trim(),
        category: q.category.trim(),
        difficulty: '',
        sourceNote: '',
        status: null,
        origin: 'pasted',
        options: options.map((o) => ({ text: o.text, isCorrect: o.correct })),
        articleIds: [],
      }
  return { ...q, text, options, errors, input }
}

export function parsePastedQuestions(raw: string, defaultCategory = ''): ParsedQuestion[] {
  const lines = raw.replace(/\r\n?/g, '\n').split('\n')
  const out: ParsedQuestion[] = []
  let cur: Omit<ParsedQuestion, 'errors' | 'input'> | null = null
  let answer: string | null = null
  let lastField: 'text' | 'explanation' | null = null

  const flush = () => {
    if (cur && (cur.text.trim() || cur.options.length)) out.push(finalize(cur, answer))
    cur = null
    answer = null
    lastField = null
  }
  const start = () => {
    cur = { index: out.length + 1, text: '', options: [], explanation: '', category: defaultCategory }
  }

  for (const line of lines) {
    if (!line.trim()) {
      if (cur && (cur as { options: unknown[] }).options.length) flush()
      continue
    }
    const labeled = LABELED_RE.exec(line)
    if (labeled && cur) {
      const key = strip(labeled[1])
      const value = labeled[2].trim()
      const c = cur as Omit<ParsedQuestion, 'errors' | 'input'>
      if (key.startsWith('explic')) {
        c.explanation = value
        lastField = 'explanation'
      } else if (key.startsWith('categ')) c.category = value
      else answer = value.replace(/[^a-fA-F]/g, '').slice(0, 1) || value
      continue
    }
    const opt = OPTION_RE.exec(line)
    if (opt && cur && (cur as { text: string }).text) {
      const c = cur as Omit<ParsedQuestion, 'errors' | 'input'>
      c.options.push({ text: opt[3].trim(), correct: !!(opt[1] || opt[4]) })
      lastField = null
      continue
    }
    // Línea de texto.
    if (!cur) start()
    const c = cur as unknown as Omit<ParsedQuestion, 'errors' | 'input'>
    if (c.options.length && lastField !== 'explanation') {
      flush()
      start()
    }
    const c2 = cur as unknown as Omit<ParsedQuestion, 'errors' | 'input'>
    if (lastField === 'explanation') c2.explanation += ' ' + line.trim()
    else {
      c2.text = (c2.text + ' ' + line.trim()).trim()
      lastField = 'text'
    }
  }
  flush()
  return out.map((q, i) => ({ ...q, index: i + 1 }))
}

// ---------------------------------------------------------------------------
// CSV (Excel)
// ---------------------------------------------------------------------------

/** Lee CSV con comillas. Detecta el separador (; , o tabulador). */
export function parseCsv(text: string): string[][] {
  const src = text.replace(/^﻿/, '')
  const firstLine = src.split(/\r?\n/, 1)[0] ?? ''
  const counts = [';', ',', '\t'].map((d) => [d, firstLine.split(d).length] as const)
  const delim = counts.sort((a, b) => b[1] - a[1])[0][0]
  const rows: string[][] = []
  let row: string[] = []
  let field = ''
  let quoted = false
  for (let i = 0; i < src.length; i++) {
    const ch = src[i]
    if (quoted) {
      if (ch === '"' && src[i + 1] === '"') {
        field += '"'
        i++
      } else if (ch === '"') quoted = false
      else field += ch
    } else if (ch === '"' && field === '') quoted = true
    else if (ch === delim) {
      row.push(field)
      field = ''
    } else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && src[i + 1] === '\n') i++
      row.push(field)
      rows.push(row)
      row = []
      field = ''
    } else field += ch
  }
  if (field !== '' || row.length) {
    row.push(field)
    rows.push(row)
  }
  return rows.filter((r) => r.some((c) => c.trim() !== ''))
}

export const CSV_TEMPLATE =
  '﻿Pregunta;Opción A;Opción B;Opción C;Opción D;Correcta;Explicación;Categoría\n' +
  '"EJEMPLO: escriba aquí su pregunta";"Primera opción";"Segunda opción";"Tercera opción";"Cuarta opción";B;"Explicación opcional";"Categoría opcional"\n'

export function parseQuestionsCsv(text: string): ParsedQuestion[] {
  const rows = parseCsv(text)
  if (rows.length < 2) return []
  const header = rows[0].map(strip)
  const find = (pred: (h: string) => boolean) => header.findIndex(pred)
  const qCol = find((h) => h.startsWith('pregunta'))
  const optCols = ['a', 'b', 'c', 'd', 'e', 'f']
    .map((l) => find((h) => h === `opcion ${l}` || h === l || h === `opcion${l}`))
    .filter((i) => i >= 0)
  const cCol = find((h) => h.startsWith('correcta') || h.startsWith('respuesta'))
  const eCol = find((h) => h.startsWith('explicacion'))
  const catCol = find((h) => h.startsWith('categoria'))
  if (qCol < 0 || optCols.length < 2) {
    return [
      {
        index: 1,
        text: '',
        options: [],
        explanation: '',
        category: '',
        errors: ['El archivo no tiene las columnas «Pregunta» y «Opción A», «Opción B»… Use la plantilla.'],
        input: null,
      },
    ]
  }
  return rows.slice(1).map((r, i) => {
    const options = optCols.map((c) => (r[c] ?? '').trim()).filter((o) => o !== '').map((t) => ({ text: t, correct: false }))
    const correctRaw = (r[cCol] ?? '').trim()
    let letter: string | null = null
    if (/^[a-fA-F]$/.test(correctRaw)) letter = correctRaw
    else if (/^[1-6]$/.test(correctRaw)) letter = String.fromCharCode(96 + Number(correctRaw))
    else if (correctRaw) {
      const idx = options.findIndex((o) => strip(o.text) === strip(correctRaw))
      letter = idx >= 0 ? String.fromCharCode(97 + idx) : correctRaw
    }
    return finalize(
      {
        index: i + 1,
        text: (r[qCol] ?? '').trim(),
        options,
        explanation: eCol >= 0 ? (r[eCol] ?? '') : '',
        category: catCol >= 0 ? (r[catCol] ?? '') : '',
      },
      letter,
    )
  })
}
