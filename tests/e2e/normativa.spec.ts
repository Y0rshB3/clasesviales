// Normativa: traer artículos desde la página o el PDF oficial (o pegando el texto),
// elegir cuáles guardar, recortarlos y resumirlos con la IA (Ollama simulado).
// Los textos son inventados para la prueba: no son normativa real.
import { test, expect, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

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

// Formato de los textos oficiales consolidados: nota de modificación, notas de vigencia,
// texto anterior (que no se debe colar) y las infracciones con su multa.
const CODE_HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><title>Código de prueba de tránsito</title></head><body>
<h2>CAPÍTULO VIII</h2><h3>ESTACIONAMIENTO DE PRUEBA</h3>
<p>ARTÍCULO 76. LUGARES PROHIBIDOS DE PRUEBA. &lt;Artículo modificado por el artículo 15 de la Ley 9999 de 2016. El nuevo texto es el siguiente:&gt; Está prohibido estacionar vehículos de prueba en los siguientes lugares:</p>
<p>1. Sobre andenes de prueba.</p><p>2. En curvas de prueba.</p><p>3. En puentes de prueba.</p>
<p>PARÁGRAFO. Texto del parágrafo de prueba.</p>
<p>Notas de Vigencia</p>
<p>- Artículo modificado por el artículo 15 de la Ley 9999 de 2016, 'por la cual se modifica el código de prueba', publicada en el Diario Oficial No. 12.345 de 21 de octubre de 2016.</p>
<p>Legislación Anterior</p><p>Texto original de la Ley 7777 de 2002:</p>
<p>ARTÍCULO 76. LUGARES PROHIBIDOS DE PRUEBA. Texto viejo de prueba que ya no rige.</p>
<h2>CAPÍTULO IX</h2><h3>SANCIONES DE PRUEBA</h3>
<p>ARTÍCULO 131. MULTAS DE PRUEBA. Los infractores de prueba serán sancionados así:</p>
<p>C. Será sancionado con multa equivalente a quince (15) salarios mínimos legales diarios vigentes (smldv) el conductor de prueba que incurra en cualquiera de las siguientes infracciones:</p>
<p>C.11. No portar el equipo de prevención y seguridad de prueba.</p>
<p>C.35. No realizar la revisión de prueba. Además el vehículo será inmovilizado.</p>
</body></html>`

const PDF_HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>body{font-family:Arial,sans-serif;font-size:14px;margin:40px}</style></head><body>
<p>DECRETO DE PRUEBA</p>
<p>Art. 10.- Cinturón de prueba.- Todos los ocupantes usan el cinturón de ejemplo.</p>
<p>Art. 11.- Casco de prueba.- Quien va en moto de ejemplo usa casco.</p>
</body></html>`

// Una guía de estudio inventada, con la forma del manual oficial de conducción: portada,
// índice (títulos y páginas), número de página arriba, título con el número después,
// listas y glosario. (El manual real no se incluye en el repositorio.)
const page = (n: number, body: string) => `<section class="page"><p class="num">${n}</p>${body}</section>`
const GUIDE_HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>
body{font-family:Arial,sans-serif;font-size:14px;margin:0}
.page{break-after:page;padding:40px}
.toc div{display:flex;justify-content:space-between;width:480px}
h1{color:#c2410c}
</style></head><body>
<section class="page"><h1>Manual de prueba para conducir</h1><p>Conceptos de ejemplo para la prueba</p></section>
<section class="page toc"><h1>CONTENIDO</h1>
<div><span>Presentación</span><span>3</span></div>
<div><span>1. Documentos de prueba</span><span>4</span></div>
<div><span>1.1. La licencia de prueba</span><span>4</span></div>
<div><span>1.2. El seguro de prueba</span><span>5</span></div>
<div><span>2. En la vía de prueba</span><span>6</span></div>
<div><span>2.1. Velocidad de prueba</span><span>6</span></div>
<div><span>2.2. Señales de prueba</span><span>7</span></div>
<div><span>Glosario</span><span>8</span></div>
</section>
${page(3, '<h1>PRESENTACIÓN</h1><p>Este manual de prueba es un material para aprender. No reemplaza la norma.</p>')}
${page(4, '<h1>Documentos de prueba 1.</h1><h2>La licencia de prueba 1.1.</h2><p>Para la licencia de prueba se necesita:</p><p>Saber leer y escribir.</p><p>Aprobar el examen de ejemplo.</p>')}
${page(5, '<h2>El seguro de prueba 1.2.</h2><p>Todo vehículo de ejemplo lleva el seguro vigente.</p>')}
${page(6, '<h1>En la vía de prueba 2.</h1><h2>Velocidad de prueba 2.1.</h2><p>En la zona escolar de ejemplo se va despacio.</p>')}
${page(7, '<h2>Señales de prueba 2.2.</h2><p>Las señales de ejemplo se respetan siempre.</p>')}
${page(8, '<h1>GLOSARIO</h1><p>Términos de ejemplo.</p><p>Andén. Parte de la vía de prueba para los peatones.</p><p>Berma. Franja de ejemplo junto a la calzada.</p><p>Calzada. Zona de prueba para los vehículos.</p><p>Carril. Parte de la calzada de ejemplo.</p><p>Glorieta. Cruce de prueba con una isla en el centro.</p>')}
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
  let guidePdf: Buffer

  test.beforeAll(async ({ browser }) => {
    const maker = await browser.newPage()
    await maker.setContent(PDF_HTML)
    pdf = await maker.pdf({ format: 'A4' })
    await maker.setContent(GUIDE_HTML)
    guidePdf = await maker.pdf({ format: 'Letter' })
    await maker.close()
    site = createServer((req, res) => {
      if (req.url === '/ley.html') {
        res.setHeader('Content-Type', 'text/html; charset=utf-8')
        return res.end(HTML)
      }
      if (req.url === '/codigo.html') {
        res.setHeader('Content-Type', 'text/html; charset=utf-8')
        return res.end(CODE_HTML)
      }
      if (req.url === '/decreto-de-prueba.pdf') {
        res.setHeader('Content-Type', 'application/pdf')
        return res.end(pdf)
      }
      if (req.url === '/Manual_de_prueba_para_conducir.pdf') {
        res.setHeader('Content-Type', 'application/pdf')
        return res.end(guidePdf)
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
    await openApp(teacher, '/normativa', { aiProvider: 'ollama', ollamaUrl: AI, ollamaModel: 'modelo-local' })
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
    await expect(cards.first()).toContainText('Artículo 2')
    await expect(cards.first()).toContainText('Prioridad del peatón')
    await expect(cards.first()).toContainText('En los pasos de prueba, el peatón cruza primero.')
    await expect(cards.first()).not.toContainText('Esta segunda parte')
    await expect(cards.first()).toContainText('Pendiente de validación')
    await expect(teacher.getByTestId('law-group').first()).toContainText('De los peatones')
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

  test('5. Texto vigente: cómo se actualizó, numerales y favoritos', async () => {
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-url').fill(`${SITE}/codigo.html`)
    await teacher.getByTestId('law-fetch').click()
    await expect(teacher.getByTestId('law-found')).toContainText('2 artículos')
    await expect(teacher.getByTestId('law-found')).toContainText('2 infracciones')
    const row = teacher.getByTestId('law-row').first()
    await expect(row.getByTestId('law-row-mod')).toHaveText(
      'Artículo modificado por el artículo 15 de la Ley 9999 de 2016, publicada en el Diario Oficial No. 12.345 de 21 de octubre de 2016',
    )
    await expect(row).not.toContainText('Texto viejo')
    await teacher.getByTestId('law-select-all').click()
    await teacher.getByTestId('law-tab-infractions').click()
    await expect(teacher.getByTestId('law-inf-row')).toHaveCount(2)
    await expect(teacher.getByTestId('law-inf-row').nth(1)).toContainText('Inmovilización')
    await teacher.getByTestId('law-select-all').click()
    await expect(teacher.getByTestId('law-source-name')).toHaveValue('Código de prueba de tránsito')
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardaron 2 artículos y 2 infracciones').last()).toBeVisible()

    const card = teacher.getByTestId('article-card').filter({ hasText: 'Artículo 76' })
    await expect(card).toContainText('LUGARES PROHIBIDOS DE PRUEBA')
    await expect(card.getByTestId('law-note')).toContainText('Ley 9999 de 2016, publicada en el Diario Oficial No. 12.345 de 21 de octubre de 2016')
    await expect(teacher.getByTestId('law-group').first()).toContainText('Estacionamiento de prueba')
    // Plegado: dos numerales; «Ver todo» muestra los tres y el parágrafo.
    await expect(card.getByTestId('law-item')).toHaveCount(2)
    await card.getByTestId('article-toggle').click()
    await expect(card.getByTestId('law-item')).toHaveCount(3)
    await expect(card.getByTestId('law-paragraph')).toHaveText('PARÁGRAFO. Texto del parágrafo de prueba.')
    await expect(card).not.toContainText('Texto viejo')
    // Favoritos.
    await card.getByTestId('article-favorite').click()
    await expect(card.getByTestId('article-favorite')).toHaveAttribute('aria-pressed', 'true')
    await teacher.getByTestId('only-favorites').click()
    await expect(teacher.getByTestId('article-card')).toHaveCount(1)
    await teacher.getByTestId('expand-all').click()
    await shot(teacher, '59-normativa-como-codigo')
    await teacher.getByTestId('only-favorites').click()
    await teacher.getByTestId('expand-all').click()
  })

  test('6. Infracciones con su multa en pesos e inmovilización', async () => {
    await teacher.getByTestId('tab-infractions').click()
    const cards = teacher.getByTestId('infraction-card')
    await expect(cards).toHaveCount(2)
    const c11 = cards.filter({ hasText: 'C11' })
    // Sin los valores del año no se inventa el valor en pesos.
    await expect(c11.getByTestId('infraction-amount')).toHaveText('Indique los valores del año')
    await expect(c11.getByTestId('infraction-units')).toHaveText('15 SMLDV')
    await expect(c11.getByTestId('infraction-immobilization')).toHaveText('No aplica inmovilización')
    await expect(cards.filter({ hasText: 'C35' }).getByTestId('infraction-immobilization')).toHaveText('Inmovilización del vehículo')
    // Valores inventados para la prueba (no son los oficiales).
    await teacher.getByTestId('fine-year').fill('2099')
    await teacher.getByTestId('fine-uvb').fill('10.000')
    await teacher.getByTestId('fine-smldv').fill('40.000')
    await teacher.getByTestId('fine-save').click()
    await expect(c11.getByTestId('infraction-amount')).toHaveText('$ 600.000')
    // Con la multa en UVB, se calcula con la UVB; y una explicación para los alumnos.
    await c11.getByTestId('infraction-edit').click()
    await teacher.getByTestId('inf-uvb').fill('52,28')
    await teacher.getByTestId('inf-refs').fill('Código de prueba: Arts. 30 y 131')
    await teacher.getByTestId('inf-explanation').fill('Revise antes de salir: equipo de prevención completo.')
    await teacher.getByTestId('inf-save').click()
    await expect(c11.getByTestId('infraction-amount')).toHaveText('$ 522.800')
    await expect(c11.getByTestId('infraction-units')).toHaveText('52,28 UVB • 15 SMLDV')
    await expect(c11).toContainText('Código de prueba: Arts. 30 y 131')
    await expect(c11.getByTestId('infraction-explanation')).toContainText('equipo de prevención completo')
    await c11.getByTestId('infraction-favorite').click()
    await expect(c11.getByTestId('infraction-favorite')).toHaveAttribute('aria-pressed', 'true')
    // Buscar «c 11» la encuentra.
    await teacher.getByLabel('Buscar artículos').fill('c 11')
    await expect(cards).toHaveCount(1)
    await shot(teacher, '60-infracciones')
    await teacher.getByLabel('Buscar artículos').fill('')
    await teacher.getByTestId('tab-articles').click()

    // En clase, el proyector muestra cómo se actualizó y los numerales en bloques.
    const art = ((await invoke(teacher, 'legal.articles', { search: 'LUGARES PROHIBIDOS' })) as { id: string }[])[0]
    const cls = await invoke(teacher, 'classes.create', { title: 'Estacionamiento de prueba', templateId: 'builtin:empty' })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'article', refId: art.id })
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage.getByTestId('law-note')).toContainText('Artículo modificado por el artículo 15 de la Ley 9999 de 2016')
    await expect(stage.getByTestId('law-item')).toHaveCount(3)
    await shot(audience, '61-alumnos-articulo-numerales')
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })

  test('7. Un manual completo como guía de estudio, por secciones y con su página', async () => {
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-url').fill(`${SITE}/Manual_de_prueba_para_conducir.pdf`)
    await teacher.getByTestId('law-fetch').click()
    const found = teacher.getByTestId('law-found')
    await expect(found).toContainText('guía o manual', { timeout: 20_000 })
    await expect(found).toContainText('11 secciones')
    await expect(teacher.getByTestId('law-guide-note')).toContainText('no reemplaza la norma')
    const rows = teacher.getByTestId('law-row')
    await expect(rows.nth(0)).toContainText('Presentación')
    await expect(rows.nth(1)).toContainText('Sección 1.1 · La licencia de prueba')
    await expect(rows.nth(1).getByTestId('law-row-page')).toHaveText('pág. 4')
    await expect(rows.nth(1)).toContainText('Saber leer y escribir.')
    await expect(rows.nth(5)).toContainText('Glosario')
    await expect(rows.nth(6)).toContainText('Andén')
    await expect(teacher.getByTestId('law-source-name')).toHaveValue('Manual de prueba para conducir')
    await teacher.getByTestId('law-select-all').click()
    await expect(teacher.getByTestId('law-save')).toHaveText('Guardar 11 secciones')
    await shot(teacher, '65-traer-manual-por-secciones')
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardaron 11 secciones').last()).toBeVisible()

    await expect(teacher.getByTestId('source-guide')).toBeVisible()
    await expect(teacher.getByTestId('source-guide-note')).toContainText('No reemplaza la norma')
    await expect(teacher.getByTestId('tab-articles')).toContainText('Secciones (11)')
    const cards = teacher.getByTestId('article-card')
    // En el orden del documento: la presentación primero y el glosario al final.
    await expect(cards.first()).toContainText('Presentación')
    await expect(cards.nth(1)).toContainText('Sección 1.1')
    await expect(cards.last()).toContainText('Glorieta')
    await expect(teacher.getByTestId('law-group').first()).toContainText('1. Documentos de prueba')
    await expect(teacher.getByTestId('law-group').last()).toContainText('Glosario')
    await expect(cards.nth(1)).toContainText('Pendiente de validación')
    await shot(teacher, '66-normativa-guia-de-estudio')

    // «Ver en el PDF» abre la página donde empieza la sección.
    const seguro = cards.filter({ hasText: 'El seguro de prueba' })
    await expect(seguro.getByTestId('article-pdf')).toHaveText(/pág\. 5/)
    await seguro.getByTestId('article-pdf').click()
    await expect(teacher.getByTestId('article-pdf-page')).toHaveText('Página 5 de 8')
    await expect(teacher.getByTestId('article-pdf-view').locator('canvas')).toBeVisible()
    await shot(teacher, '67-ver-seccion-en-el-pdf')
    await teacher.getByTestId('modal-close').last().click()

    // En clase, el proyector dice «Sección 2.1».
    const art = ((await invoke(teacher, 'legal.articles', { search: 'zona escolar de ejemplo' })) as { id: string }[])[0]
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase con el manual', templateId: 'builtin:empty' })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'article', refId: art.id })
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 } })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    await expect(audience.getByTestId('audience-stage')).toContainText('Sección 2.1 · Velocidad de prueba')
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })

  test('8. Traer de nuevo el mismo manual no duplica, y «Ya revisé todo»', async () => {
    // El profesor ya trabajó sobre una sección: la marcó como favorita.
    const seguro = teacher.getByTestId('article-card').filter({ hasText: 'El seguro de prueba' })
    await seguro.getByTestId('article-favorite').click()
    await expect(seguro.getByTestId('article-favorite')).toHaveAttribute('aria-pressed', 'true')

    // Vuelve a traer el mismo manual: la aplicación reconoce la guía que ya tiene.
    await teacher.getByTestId('import-law').click()
    await teacher.getByTestId('law-url').fill(`${SITE}/Manual_de_prueba_para_conducir.pdf`)
    await teacher.getByTestId('law-fetch').click()
    await expect(teacher.getByTestId('law-found')).toContainText('11 secciones', { timeout: 20_000 })
    await expect(teacher.getByTestId('law-existing-note')).toContainText('Ya tiene «Manual de prueba para conducir»')
    await expect(teacher.getByTestId('law-existing-note')).toContainText('nada se duplica')
    await teacher.getByTestId('law-select-all').click()
    await shot(teacher, '84-traer-de-nuevo-sin-duplicar')
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('11 secciones quedaron igual.').last()).toBeVisible()
    await expect(teacher.getByTestId('tab-articles')).toContainText('Secciones (11)')
    await expect(seguro.getByTestId('article-favorite')).toHaveAttribute('aria-pressed', 'true')
    const guides = ((await invoke(teacher, 'legal.sources')) as { name: string; kind: string }[]).filter((s) => s.kind === 'guide')
    expect(guides).toHaveLength(1)

    // «Ya revisé todo»: de una vez, con una pregunta antes.
    await expect(teacher.getByTestId('article-card').nth(1)).toContainText('Pendiente de validación')
    await teacher.getByTestId('validate-all').click()
    await expect(teacher.getByTestId('validate-all-confirm')).toBeVisible()
    await shot(teacher, '85-ya-revise-todo')
    await teacher.getByTestId('validate-all-confirm').click()
    await expect(teacher.getByText('quedaron como validados').last()).toBeVisible()
    await expect(teacher.getByTestId('validate-all')).toHaveCount(0)
    await expect(teacher.getByTestId('article-card').filter({ hasText: 'Pendiente de validación' })).toHaveCount(0)
    await expect(teacher.getByTestId('article-card').nth(1)).toContainText('Validada')
  })

  test('9. Un manual largo: temas plegables y una sección larga por pantallas en el proyector', async () => {
    const guide = ((await invoke(teacher, 'legal.sources')) as { id: string; kind: string }[]).find((s) => s.kind === 'guide')!
    // Un capítulo más, con una sección larga (como las del manual oficial) y otras cortas.
    const long = Array.from({ length: 30 }, (_, i) => `Párrafo ${i + 1} de prueba: al conducir se respetan las señales, se cede el paso al peatón y se mantiene una distancia segura con el vehículo de adelante.`).join('\n')
    const extra = [
      { number: '3.1', title: 'Conducción segura de prueba', text: long },
      ...Array.from({ length: 5 }, (_, i) => ({ number: `3.${i + 2}`, title: `Tema corto ${i + 1}`, text: `Texto corto de prueba ${i + 1}.` })),
    ].map((d) => ({ ...d, category: '3. Seguridad de prueba', modifications: '', page: null }))
    const report = await invoke(teacher, 'legal.importArticles', { target: { sourceId: guide.id, newSource: null }, articles: extra })
    expect(report).toMatchObject({ added: 6, updated: 0, unchanged: 0 })
    await teacher.reload()
    await teacher.locator('.list-item', { hasText: 'Manual de prueba para conducir' }).click()
    await expect(teacher.getByTestId('tab-articles')).toContainText('Secciones (17)')

    // Con tantas secciones, los temas del índice llegan plegados.
    const groups = teacher.getByTestId('law-group')
    await expect(groups.filter({ hasText: '3. Seguridad de prueba' })).toContainText('6 entradas · 6 por revisar')
    await expect(groups.first()).toHaveAttribute('aria-expanded', 'false')
    await expect(teacher.getByTestId('article-card')).toHaveCount(0)
    await shot(teacher, '86-normativa-temas-plegados')
    await groups.filter({ hasText: '3. Seguridad de prueba' }).click()
    await expect(teacher.getByTestId('article-card')).toHaveCount(6)
    await teacher.getByTestId('toggle-groups').click()
    await expect(teacher.getByTestId('article-card')).toHaveCount(17)
    // Buscar no depende de tildes ni mayúsculas.
    await teacher.getByLabel('Buscar artículos').fill('CONDUCCION segura')
    await expect(teacher.getByTestId('article-card')).toHaveCount(1)
    await expect(teacher.getByTestId('article-card')).toContainText('Conducción segura de prueba')
    await teacher.getByLabel('Buscar artículos').fill('')

    // En clase: la sección larga no se corta ni se achica, se pasa por pantallas.
    const art = ((await invoke(teacher, 'legal.articles', { search: 'Conducción segura de prueba' })) as { id: string }[])[0]
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase con una sección larga', templateId: 'builtin:empty' })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'article', refId: art.id })
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 } })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    await goTo(teacher, '/en-clase')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toContainText('Sección 3.1 · Conducción segura de prueba')
    const pageMark = stage.getByTestId('article-page')
    await expect(pageMark).toHaveText(/^1 de \d+$/)
    const total = Number((await pageMark.textContent())!.split(' de ')[1])
    expect(total).toBeGreaterThanOrEqual(3)
    await expect(stage).toContainText('Párrafo 1 de prueba')
    await expect(stage).not.toContainText('Párrafo 30 de prueba')
    // El texto cabe en su sitio (nada queda cortado por debajo).
    const fits = () => stage.getByTestId('article-body').evaluate((el) => el.scrollHeight <= el.clientHeight + 1)
    expect(await fits()).toBe(true)
    await expect(teacher.getByTestId('page-label')).toHaveText(`Texto: pantalla 1 de ${total}`)
    await shot(audience, '87-alumnos-seccion-por-pantallas')
    await shot(teacher, '88-mi-pantalla-seccion-por-pantallas')

    // «Siguiente» pasa de pantalla; al llegar a la última, el texto termina.
    await teacher.getByTestId('next').click()
    await expect(pageMark).toHaveText(`2 de ${total}`)
    await expect(stage).not.toContainText('Párrafo 1 de prueba:')
    expect(await fits()).toBe(true)
    await teacher.getByLabel('Pantalla anterior del texto').click()
    await expect(pageMark).toHaveText(`1 de ${total}`)
    for (let i = 1; i < total; i++) await teacher.getByLabel('Pantalla siguiente del texto').click()
    await expect(pageMark).toHaveText(`${total} de ${total}`)
    await expect(stage).toContainText('Párrafo 30 de prueba')
    await expect(teacher.getByLabel('Pantalla siguiente del texto')).toBeDisabled()
    expect(await fits()).toBe(true)
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })
})
