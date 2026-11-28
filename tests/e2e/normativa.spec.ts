// Normativa: traer artículos desde la página o el PDF oficial (o pegando el texto),
// elegir cuáles guardar, recortarlos y resumirlos con la IA (Ollama simulado).
// Los textos son inventados para la prueba: no son normativa real.
import { test, expect, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { resolve } from 'node:path'

const SHOTS = resolve('docs/capturas')
const SITE = 'http://127.0.0.1:11997'
const AI = 'http://127.0.0.1:11996'

const HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><title>Reglamento de prueba de tránsito</title></head><body>
<nav>Inicio · Normas · Contacto</nav>
<h1>Reglamento de prueba de tránsito</h1>
<h2>CAPÍTULO I</h2><h3>DE LOS PEATONES</h3>
<p>Artículo 1.- Objeto.- Este reglamento de prueba ordena el tránsito de ejemplo.</p>
<p>Artículo 2.- Prioridad del peatón.- En los pasos de prueba, el peatón cruza primero. El conductor reduce la velocidad y se detiene. Esta segunda parte es larga y el profesor la recorta.</p>
<h2>CAPÍTULO II</h2><h3>DEL SEMÁFORO</h3>
<p>Artículo 3.- Luz roja.- Con luz roja de prueba, el vehículo se detiene antes de la línea.</p>
<p>Artículo 4.- Peatones y semáforo.- El peatón de prueba cruza con la figura verde.</p>
</body></html>`

const PDF_HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>body{font-family:Arial,sans-serif;font-size:14px;margin:40px}</style></head><body>
<p>DECRETO DE PRUEBA</p>
<p>Art. 10.- Cinturón de prueba.- Todos los ocupantes usan el cinturón de ejemplo.</p>
<p>Art. 11.- Casco de prueba.- Quien va en moto de ejemplo usa casco.</p>
</body></html>`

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

test.describe.serial('Normativa: traer artículos y resumirlos', () => {
  let teacher: Page
  let site: Server
  let ai: Server
  let pdf: Buffer

  test.beforeAll(async ({ browser }) => {
    const maker = await browser.newPage()
    await maker.setContent(PDF_HTML)
    pdf = await maker.pdf({ format: 'A4' })
    await maker.close()
    site = createServer((req, res) => {
      if (req.url === '/ley.html') {
        res.setHeader('Content-Type', 'text/html; charset=utf-8')
        return res.end(HTML)
      }
      if (req.url === '/decreto-de-prueba.pdf') {
        res.setHeader('Content-Type', 'application/pdf')
        return res.end(pdf)
      }
      res.statusCode = 404
      res.end('no')
    })
    ai = createServer((req, res) => {
      res.setHeader('Content-Type', 'application/json')
      if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'modelo-local' }] }))
      res.end(JSON.stringify({ message: { role: 'assistant', content: JSON.stringify({ text: 'Con luz roja hay que detenerse antes de la línea.' }) } }))
    })
    await new Promise<void>((r) => site.listen(11997, '127.0.0.1', () => r()))
    await new Promise<void>((r) => ai.listen(11996, '127.0.0.1', () => r()))
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    await teacher.goto('/')
    await invoke(teacher, 'settings.update', { patch: { firstRunDone: true, aiProvider: 'ollama', ollamaUrl: AI, ollamaModel: 'modelo-local' } })
    await teacher.goto('/#/normativa')
    await teacher.reload()
    await expect(teacher.getByTestId('legislation')).toBeVisible()
  })

  test.afterAll(() => {
    site.close()
    ai.close()
  })

  test('1. Desde Internet: buscar, traer la página oficial, elegir y recortar', async () => {
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-query').fill('reglamento de tránsito')
    await teacher.getByTestId('law-search').click()
    const opened = await teacher.evaluate(() => (window as unknown as { __AULA_TEST__?: { opened?: string[] } }).__AULA_TEST__?.opened ?? [])
    expect(opened.at(-1)).toContain('google.com/search?q=reglamento%20de%20tr%C3%A1nsito%20texto%20oficial')
    await teacher.getByTestId('law-url').fill(`${SITE}/ley.html`)
    await teacher.getByTestId('law-fetch').click()
    await expect(teacher.getByTestId('law-found')).toContainText('4 artículos')
    await expect(teacher.getByTestId('law-source-name')).toHaveValue('Reglamento de prueba de tránsito')
    // Buscar «peatón» y marcar los encontrados (artículos 2 y 4).
    await teacher.getByTestId('law-filter').fill('peatón')
    await expect(teacher.getByTestId('law-row')).toHaveCount(2)
    await teacher.getByTestId('law-select-all').click()
    // Recortar el artículo 2: quedarse con la primera oración.
    await teacher.getByTestId('law-row').first().getByTestId('law-row-edit').click()
    await teacher.getByTestId('law-row-text').fill('En los pasos de prueba, el peatón cruza primero.')
    await teacher.getByTestId('law-filter').fill('')
    await expect(teacher.getByTestId('law-row')).toHaveCount(4)
    await shot(teacher, '43-traer-articulos')
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardaron 2 artículos').last()).toBeVisible()
    const cards = teacher.getByTestId('article-card')
    await expect(cards).toHaveCount(2)
    await expect(cards.first()).toContainText('Artículo 2 · Prioridad del peatón')
    await expect(cards.first()).toContainText('En los pasos de prueba, el peatón cruza primero.')
    await expect(cards.first()).not.toContainText('Esta segunda parte')
    await expect(cards.first()).toContainText('Pendiente de validación')
    await expect(cards.first()).toContainText('De los peatones')
  })

  test('2. Desde el PDF oficial (por su dirección) a la misma fuente', async () => {
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-url').fill(`${SITE}/decreto-de-prueba.pdf`)
    await teacher.getByTestId('law-fetch').click()
    await expect(teacher.getByTestId('law-found')).toContainText('2 artículos', { timeout: 20_000 })
    await expect(teacher.getByTestId('law-row').first()).toContainText('Artículo 10 · Cinturón de prueba')
    await expect(teacher.getByTestId('law-target')).toHaveValue('__new')
    await teacher.getByTestId('law-target').selectOption({ label: 'Reglamento de prueba de tránsito' })
    await teacher.getByTestId('law-select-all').click()
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardaron 2 artículos').last()).toBeVisible()
    await expect(teacher.getByTestId('article-card')).toHaveCount(4)
    // El PDF también quedó en Materiales.
    const resources = (await invoke(teacher, 'resources.list', {})) as { title: string; kind: string }[]
    expect(resources.some((r) => r.kind === 'pdf' && r.title === 'decreto de prueba')).toBe(true)
  })

  test('3. Pegando el texto, y Transiteca bloqueada', async () => {
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-url').fill('https://www.transiteca.com/ley')
    await teacher.getByTestId('law-fetch').click()
    await expect(teacher.getByText('no copia contenido de Transiteca')).toBeVisible()
    await teacher.getByTestId('law-origin-paste').click()
    await teacher.getByTestId('law-paste').fill('TEXTO DE PRUEBA\nArtículo 20.- Velocidad de prueba.- Se circula despacio en la zona de ejemplo.\nArtículo 21.- Otro artículo de prueba.\n')
    await teacher.getByTestId('law-split').click()
    await expect(teacher.getByTestId('law-found')).toContainText('2 artículos')
    await teacher.getByTestId('law-select-all').click()
    await teacher.getByTestId('law-source-name').fill('Texto pegado de prueba')
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardaron 2 artículos').last()).toBeVisible()
    const sources = (await invoke(teacher, 'legal.sources')) as { name: string; validationStatus: string }[]
    const mine = sources.filter((s) => ['Reglamento de prueba de tránsito', 'Texto pegado de prueba'].includes(s.name))
    expect(mine).toHaveLength(2)
    expect(mine.every((s) => s.validationStatus === 'pending')).toBe(true)
  })

  test('4. Resumir con la IA, revisar y verlo en el proyector', async () => {
    // Artículo 3 (luz roja): se trae de la página para resumirlo.
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-url').fill(`${SITE}/ley.html`)
    await teacher.getByTestId('law-fetch').click()
    await teacher.getByTestId('law-filter').fill('luz roja')
    await teacher.getByTestId('law-select-all').click()
    // Misma dirección que antes: se agrega a esa fuente sin elegirla.
    await expect(teacher.getByTestId('law-target')).not.toHaveValue('__new')
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardó 1 artículo').last()).toBeVisible()
    const card = teacher.getByTestId('article-card').filter({ hasText: 'Luz roja' })
    await card.getByTestId('article-summary').click()
    await teacher.getByTestId('summary-ai').click()
    await expect(teacher.getByTestId('summary-text')).toHaveValue('Con luz roja hay que detenerse antes de la línea.')
    await expect(teacher.getByText('Es un borrador de la IA')).toBeVisible()
    await shot(teacher, '44-resumen-ia')
    await teacher.getByTestId('summary-reviewed').check()
    await teacher.getByTestId('summary-save').click()
    await expect(card).toContainText('Resumen revisado')
    await expect(card.getByTestId('article-summary-text')).toContainText('Con luz roja hay que detenerse')

    // En clase: el proyector muestra el resumen y, abajo, el texto oficial.
    const articles = (await invoke(teacher, 'legal.articles', { search: 'Luz roja' })) as { id: string }[]
    const cls = await invoke(teacher, 'classes.create', { title: 'Normas de prueba', templateId: 'builtin:empty' })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'article', refId: articles[0].id })
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'article')
    await expect(stage).toContainText('En palabras simples')
    await expect(stage).toContainText('Con luz roja hay que detenerse antes de la línea.')
    await expect(stage).toContainText('Texto pendiente de validación')
    await shot(audience, '45-alumnos-resumen')
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })
})
