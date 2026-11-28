// Asistente IA guiado: «¿Qué quiere hacer?» y la clase completa paso a paso
// (plan → diapositivas → preguntas), con un Ollama simulado.
import { test, expect, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { resolve } from 'node:path'
import { openApp, goTo } from './fixtures'

const SHOTS = resolve('docs/capturas')
const AI = 'http://127.0.0.1:11995'

const PLAN = {
  blocks: [
    { title: 'Bienvenida', kind: 'intro', minutes: 5, ideas: 'Pregunte quién conduce.' },
    { title: 'Quién pasa primero', kind: 'content', minutes: 25, ideas: 'Casos en cruces sin señales.' },
    { title: 'Video', kind: 'video', minutes: 10, ideas: '' },
    { title: 'Preguntas', kind: 'quiz', minutes: 15, ideas: '' },
    { title: 'Cierre', kind: 'closing', minutes: 5, ideas: 'Resumen en tres frases.' },
  ],
}
const SLIDES = {
  slides: [
    { layout: 'title', title: 'Prioridad de paso', body: 'Clase de prueba' },
    { layout: 'bullets', title: 'Ideas clave', body: 'Mirar antes de entrar\nCeder cuando corresponde\nComunicar con la direccional', notes: 'Pida un ejemplo.' },
    { layout: 'big_text', title: 'Ante la duda, ceda el paso', body: '' },
  ],
}
const QUESTIONS = {
  questions: [
    { question: '¿Qué hacer ante la duda en un cruce?', options: ['Ceder el paso', 'Acelerar', 'Tocar la bocina', 'Frenar de golpe'], correctOptionIndex: 0, explanation: 'Es lo más seguro.' },
    { question: '¿Para qué sirve la direccional?', options: ['Avisar la maniobra', 'Decorar', 'Pedir paso', 'Nada'], correctOptionIndex: 0, explanation: 'Comunica lo que hará.' },
  ],
}

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

async function shot(page: Page, name: string) {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 15_000 })
  await page.waitForTimeout(400)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

test.describe.serial('Asistente IA guiado', () => {
  let teacher: Page
  let ai: Server

  test.beforeAll(async ({ browser }) => {
    ai = createServer((req, res) => {
      let body = ''
      req.on('data', (c) => (body += c))
      req.on('end', () => {
        res.setHeader('Content-Type', 'application/json')
        if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'modelo-local' }] }))
        const content = body.includes('plan de clase') ? PLAN : body.includes('diapositivas para una clase') ? SLIDES : QUESTIONS
        res.end(JSON.stringify({ message: { role: 'assistant', content: JSON.stringify(content) } }))
      })
    })
    await new Promise<void>((r) => ai.listen(11995, '127.0.0.1', () => r()))
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    await openApp(teacher, '/asistente', { aiProvider: 'ollama', ollamaUrl: AI, ollamaModel: 'modelo-local' })
    await expect(teacher.getByText('¿Qué quiere hacer?')).toBeVisible()
  })

  test.afterAll(() => ai.close())

  test('1. Una clase completa, paso a paso', async () => {
    await shot(teacher, '48-asistente-inicio')
    await teacher.getByTestId('ai-goal-full_class').click()
    await expect(teacher.getByTestId('ai-steps')).toContainText('El plan de la clase')
    await teacher.getByTestId('ai-topic').fill('Prioridad de paso')
    await teacher.getByTestId('duration-60').click()
    // Paso 1: el plan.
    await teacher.getByTestId('ai-run').click()
    await expect(teacher.getByTestId('ai-plan')).toContainText('Quién pasa primero')
    await teacher.getByTestId('ai-create-class').click()
    // Paso 2: diapositivas, que van al tema principal.
    await expect(teacher.getByTestId('ai-steps').locator('.current')).toContainText('Las diapositivas')
    await expect(teacher.getByTestId('ai-block').locator('option:checked')).toHaveText(/Quién pasa primero/)
    await teacher.getByTestId('ai-run').click()
    await expect(teacher.getByTestId('ai-slides')).toBeVisible()
    await teacher.getByTestId('ai-create-deck').click()
    // Paso 3: preguntas, que van a «Preguntas».
    await expect(teacher.getByTestId('ai-steps').locator('.current')).toContainText('Las preguntas')
    await expect(teacher.getByTestId('ai-block').locator('option:checked')).toHaveText(/Preguntas/)
    await teacher.getByTestId('ai-run').click()
    await expect(teacher.getByTestId('ai-drafts')).toBeVisible()
    await teacher.getByTestId('ai-save').click()
    // Lista.
    const done = teacher.getByTestId('ai-full-done')
    await expect(done).toContainText('¡Su clase está armada!')
    await expect(done).toContainText('Diapositivas «Prioridad de paso» en «Quién pasa primero»')
    await expect(done).toContainText('2 preguntas en «Preguntas»')
    await shot(teacher, '49-asistente-clase-lista')
    await teacher.getByTestId('ai-open-class').click()
    await expect(teacher.getByTestId('editor-title')).toHaveValue('Prioridad de paso')
    await expect(teacher.getByTestId('timebar')).toContainText('Total planificado: 1 h de 1 h')
    await expect(teacher.getByTestId('item-1')).toContainText('Prioridad de paso')
    await expect(teacher.getByTestId('item-3')).toHaveCount(2)
  })

  test('2. Diapositivas para una clase que ya tiene', async () => {
    await goTo(teacher, '/asistente')
    await teacher.getByTestId('ai-goal-slides').click()
    await teacher.getByTestId('ai-for-class').click()
    await teacher.getByTestId('ai-class').selectOption({ label: 'Prioridad de paso' })
    await expect(teacher.getByTestId('ai-topic')).toHaveValue('Prioridad de paso')
    await expect(teacher.getByTestId('ai-block').locator('option:checked')).toHaveText(/Quién pasa primero/)
    await teacher.getByTestId('ai-run').click()
    await teacher.getByTestId('ai-create-deck').click()
    await expect(teacher.getByTestId('slides-editor')).toBeVisible()
    const classes = (await invoke(teacher, 'classes.list', {})) as { id: string; title: string }[]
    const cls = await invoke(teacher, 'classes.get', { id: classes.find((c) => c.title === 'Prioridad de paso')!.id })
    expect(cls.blocks[1].items).toHaveLength(2)
  })

  test('3. Buscar y guardar artículos lleva a «Traer artículos»', async () => {
    await goTo(teacher, '/asistente')
    await teacher.getByTestId('ai-goal-law').click()
    await teacher.getByTestId('ai-law-query').fill('ley de tránsito')
    await teacher.getByTestId('ai-law-go').click()
    await expect(teacher.getByTestId('legislation')).toBeVisible()
    await expect(teacher.getByTestId('law-query')).toHaveValue('ley de tránsito')
  })
})
