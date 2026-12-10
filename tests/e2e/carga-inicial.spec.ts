// Carga inicial: el manual que «viene con la aplicación» queda solo en Normativa, por temas,
// la primera vez que se abre. Aquí el manual es inventado (el puente lo recibe con
// `/test/starter`); el de verdad va en src-tauri/resources/carga-inicial.
import { test, expect, type Page } from '@playwright/test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

const SHOTS = resolve('docs/capturas')
const DIR = resolve('tmp-e2e/carga-inicial')
const NAME = 'Manual inventado de la carga inicial'
const ISSUER = 'Entidad de prueba de tránsito'
const NOTES = 'Edición de prueba. Copia sin cambios del PDF, incluida con la aplicación.'
// Un PDF sin índice ni secciones: la carga inicial no lo puede separar.
const BAD_DIR = resolve('tmp-e2e/carga-inicial-rota')
const BAD_NAME = 'Manual inventado que no se deja separar'
// La clase que se arma consultando el manual como un diccionario.
const CLASS = 'Clase armada con el manual'

const page = (n: number, body: string) => `<section class="page"><p class="num">${n}</p>${body}</section>`
const MANUAL_HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>
body{font-family:Arial,sans-serif;font-size:14px;margin:0}
.page{break-after:page;padding:40px}
.toc div{display:flex;justify-content:space-between;width:480px}
h1{color:#1d4ed8}
</style></head><body>
<section class="page"><h1>${NAME}</h1><p>Texto de ejemplo para la prueba: no es normativa real.</p></section>
<section class="page toc"><h1>CONTENIDO</h1>
<div><span>Presentación</span><span>3</span></div>
<div><span>1. Papeles de la carga</span><span>4</span></div>
<div><span>1.1. El permiso de la carga</span><span>4</span></div>
<div><span>1.2. La póliza de la carga</span><span>5</span></div>
<div><span>2. Rodar con la carga</span><span>6</span></div>
<div><span>2.1. Distancia de la carga</span><span>6</span></div>
<div><span>2.2. Luces de la carga</span><span>7</span></div>
<div><span>Glosario</span><span>8</span></div>
</section>
${page(3, '<h1>PRESENTACIÓN</h1><p>Este manual inventado sirve para probar la carga inicial. No reemplaza la norma.</p>')}
${page(4, '<h1>Papeles de la carga 1.</h1><h2>El permiso de la carga 1.1.</h2><p>El permiso de ejemplo se lleva siempre a la mano.</p>')}
${page(5, '<h2>La póliza de la carga 1.2.</h2><p>La póliza de ejemplo debe estar vigente.</p>')}
${page(6, '<h1>Rodar con la carga 2.</h1><h2>Distancia de la carga 2.1.</h2><p>Se deja una distancia de ejemplo con el vehículo de adelante.</p>')}
${page(7, '<h2>Luces de la carga 2.2.</h2><p>Las luces de ejemplo se encienden al anochecer.</p>')}
${page(8, '<h1>GLOSARIO</h1><p>Términos de ejemplo.</p><p>Acera. Parte de ejemplo para caminar.</p><p>Bahía. Zona de ejemplo para detenerse.</p><p>Carril. Franja de ejemplo para una fila de vehículos.</p><p>Desvío. Camino de ejemplo cuando la vía está cerrada.</p><p>Esquina. Punto de ejemplo donde se cruzan dos vías.</p><p>Faro. Luz de ejemplo del vehículo.</p>')}
</body></html>`

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

/** Le dice al puente dónde está la carga inicial (o que no hay). */
async function setStarter(page: Page, dir: string | null) {
  await page.evaluate(async (d) => {
    await fetch('/test/starter', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(d) })
  }, dir)
}

interface Source {
  id: string
  name: string
  kind: string
  issuer: string
  notes: string
  resourceId: string | null
  articleCount: number
  validationStatus: string
}
const guides = async (page: Page) => ((await invoke(page, 'legal.sources')) as Source[]).filter((s) => s.kind === 'guide' && s.name === NAME)

test.describe.serial('Carga inicial: el manual que viene con la aplicación', () => {
  let teacher: Page

  test.beforeAll(async ({ browser }) => {
    const maker = await browser.newPage()
    await maker.setContent(MANUAL_HTML)
    const pdf = await maker.pdf({ format: 'Letter' })
    await maker.setContent('<p>Una sola hoja de ejemplo, sin índice y sin secciones.</p>')
    const bad = await maker.pdf({ format: 'Letter' })
    await maker.close()
    mkdirSync(BAD_DIR, { recursive: true })
    writeFileSync(resolve(BAD_DIR, 'Manual_roto.pdf'), bad)
    writeFileSync(resolve(BAD_DIR, 'carga-inicial.json'), JSON.stringify({ manual: { file: 'Manual_roto.pdf', name: BAD_NAME } }))
    mkdirSync(DIR, { recursive: true })
    writeFileSync(resolve(DIR, 'Manual_inventado.pdf'), pdf)
    writeFileSync(resolve(DIR, 'carga-inicial.json'), JSON.stringify({ manual: { file: 'Manual_inventado.pdf', name: NAME, issuer: ISSUER, notes: NOTES } }))
    teacher = await browser.newPage()
  })

  test.afterAll(async () => {
    // Las demás pruebas siguen sin carga inicial y sin este manual.
    for (const c of (await invoke(teacher, 'classes.list', {})) as { id: string; title: string }[])
      if (c.title === CLASS) await invoke(teacher, 'classes.delete', { id: c.id })
    for (const g of await guides(teacher)) await invoke(teacher, 'legal.deleteSource', { id: g.id })
    for (const r of (await invoke(teacher, 'resources.list', {})) as { id: string; title: string }[])
      if (r.title === NAME || r.title === BAD_NAME) await invoke(teacher, 'resources.delete', { id: r.id })
    await invoke(teacher, 'settings.update', { patch: { starterDone: true, starterWarned: false } })
    await setStarter(teacher, null)
    await teacher.close()
  })

  test('1. Al abrir la aplicación, el manual queda en Normativa por temas, sin elegir ningún archivo', async () => {
    await openApp(teacher, '/', { starterDone: false })
    expect(await invoke(teacher, 'starter.available')).toBeNull()
    expect(await guides(teacher)).toHaveLength(0)

    // La aplicación «trae» el manual. Al abrirla, lo carga sola y avisa.
    await setStarter(teacher, DIR)
    expect(await invoke(teacher, 'starter.available')).toBe(NAME)
    await teacher.reload()
    const toast = teacher.locator('.toast', { hasText: 'ya está en Normativa, separado por temas' })
    await expect(toast).toBeVisible({ timeout: 30_000 })
    await expect(toast).toContainText(NAME)

    // Quedó como guía de estudio: con su nombre oficial, de quién es, su PDF y pendiente de validar.
    const [guide] = await guides(teacher)
    expect(guide).toMatchObject({ issuer: ISSUER, notes: NOTES, validationStatus: 'pending', articleCount: 12 })
    expect(guide.resourceId).toBeTruthy()
    expect(((await invoke(teacher, 'settings.get')) as { starterDone: boolean }).starterDone).toBe(true)
    expect(((await invoke(teacher, 'home.summary')) as { guideCount: number }).guideCount).toBeGreaterThan(0)
    // El PDF está en Materiales con el nombre del manual, no con el del archivo.
    const pdf = ((await invoke(teacher, 'resources.list', {})) as { id: string; title: string; kind: string }[]).find((r) => r.id === guide.resourceId)
    expect(pdf).toMatchObject({ title: NAME, kind: 'pdf' })

    // «Ver» lleva a Normativa, con el manual abierto y sus secciones bajo los temas del índice.
    await toast.getByRole('button', { name: 'Ver' }).click()
    await expect(teacher.getByTestId('source-guide')).toBeVisible()
    await expect(teacher.getByTestId('source-guide-note')).toContainText('No reemplaza la norma')
    await expect(teacher.getByTestId('tab-articles')).toContainText('Secciones (12)')
    const groups = teacher.getByTestId('law-group')
    await expect(groups.first()).toContainText('1. Papeles de la carga')
    await expect(groups.nth(1)).toContainText('2. Rodar con la carga')
    await expect(groups.last()).toContainText('Glosario')
    const cards = teacher.getByTestId('article-card')
    await expect(cards.first()).toContainText('Presentación')
    await expect(cards.nth(1)).toContainText('Sección 1.1')
    await expect(cards.nth(1)).toContainText('El permiso de ejemplo se lleva siempre a la mano.')
    await expect(cards.nth(1)).toContainText('Pendiente de validación')
    await expect(cards.last()).toContainText('Faro')
    await expect(teacher.locator('.toast')).toHaveCount(0, { timeout: 15_000 })
    await teacher.waitForTimeout(400)
    await teacher.screenshot({ path: resolve(SHOTS, '89-manual-ya-cargado.jpg'), type: 'jpeg', quality: 82 })
  })

  test('2. Se hace una sola vez: ni se duplica al volver a abrir ni vuelve sola si el profesor la borra', async () => {
    await goTo(teacher, '/', { reload: true })
    await teacher.waitForTimeout(1500)
    expect(await guides(teacher)).toHaveLength(1)
    await expect(teacher.locator('.toast')).toHaveCount(0)

    const [guide] = await guides(teacher)
    await invoke(teacher, 'legal.deleteSource', { id: guide.id })
    await goTo(teacher, '/', { reload: true })
    await teacher.waitForTimeout(1500)
    expect(await guides(teacher)).toHaveLength(0)

    // En Inicio, el paso del manual ya no manda a descargarlo: la aplicación lo trae.
    await invoke(teacher, 'settings.update', { patch: { firstStepsHidden: false } })
    await goTo(teacher, '/', { reload: true })
    const step = teacher.getByTestId('first-step-manual')
    await expect(step).toHaveAttribute('data-done', 'false')
    await expect(step).toContainText('Aula Digital ya lo trae')
    await expect(step).not.toContainText('Descargue')
    await expect(teacher.getByTestId('first-step-manual-go')).toHaveText('Cargar el manual')
  })

  test('3. Si la borró, la vuelve a cargar desde «Traer artículos», sin buscar el PDF', async () => {
    await teacher.getByTestId('first-step-manual-go').click()
    await expect(teacher.getByTestId('law-starter-hint')).toContainText(NAME)
    await teacher.getByTestId('law-use-starter').click()
    const found = teacher.getByTestId('law-found')
    await expect(found).toContainText('guía o manual', { timeout: 20_000 })
    await expect(found).toContainText('12 secciones')
    await expect(teacher.getByTestId('law-source-name')).toHaveValue(NAME)
    await teacher.getByTestId('law-select-all').click()
    await teacher.getByTestId('law-save').click()
    await expect(teacher.getByText('Se guardaron 12 secciones').last()).toBeVisible()
    const [guide] = await guides(teacher)
    expect(guide).toMatchObject({ issuer: ISSUER, notes: NOTES, articleCount: 12 })
    // El mismo PDF de Materiales: no hay dos copias.
    const copies = ((await invoke(teacher, 'resources.list', {})) as { title: string }[]).filter((r) => r.title === NAME)
    expect(copies).toHaveLength(1)
  })

  test('4. Si el manual no se puede separar, no guarda nada a medias y avisa una sola vez', async () => {
    const warnings: string[] = []
    teacher.on('console', (m) => {
      if (m.type() === 'warning' && m.text().startsWith('Carga inicial')) warnings.push(m.text())
    })
    const sourcesBefore = ((await invoke(teacher, 'legal.sources')) as Source[]).length
    await setStarter(teacher, BAD_DIR)
    await invoke(teacher, 'settings.update', { patch: { starterDone: false, starterWarned: false } })
    await goTo(teacher, '/', { reload: true })
    const toast = teacher.locator('.toast', { hasText: 'No se pudo preparar el manual que viene con la aplicación' })
    await expect(toast).toBeVisible({ timeout: 30_000 })
    await expect(toast).toContainText('Normativa → Traer artículos')
    expect(warnings).toHaveLength(1)
    // Ninguna guía a medias, y la carga queda pendiente para otro intento.
    expect((await invoke(teacher, 'legal.sources')) as Source[]).toHaveLength(sourcesBefore)
    expect((await invoke(teacher, 'settings.get')) as { starterDone: boolean; starterWarned: boolean }).toMatchObject({ starterDone: false, starterWarned: true })

    // Al abrir de nuevo lo intenta otra vez, pero ya no repite el aviso.
    await goTo(teacher, '/', { reload: true })
    await expect.poll(() => warnings.length, { timeout: 30_000 }).toBe(2)
    await teacher.waitForTimeout(600)
    await expect(teacher.locator('.toast')).toHaveCount(0)
    expect((await invoke(teacher, 'legal.sources')) as Source[]).toHaveLength(sourcesBefore)
    // El PDF no se copia dos veces a Materiales.
    const copies = ((await invoke(teacher, 'resources.list', {})) as { title: string }[]).filter((r) => r.title === BAD_NAME)
    expect(copies).toHaveLength(1)
  })

  test('5. Como un diccionario: «Usar este tema en una clase» lo agrega completo y dice de qué páginas sale', async () => {
    const [guide] = await guides(teacher)
    await goTo(teacher, `/normativa?fuente=${guide.id}`, { reload: true })
    await expect(teacher.getByTestId('source-guide')).toBeVisible()
    const topic = teacher.locator('.law-group-row', { hasText: '1. Papeles de la carga' })
    await topic.getByTestId('group-use').click()
    const what = teacher.getByTestId('use-what')
    await expect(what).toContainText('1. Papeles de la carga')
    await expect(what).toContainText(`2 secciones · págs. 4 a 5 de «${NAME}»`)
    await teacher.getByTestId('use-class').selectOption('__new')
    await expect(teacher.getByTestId('use-new-title')).toHaveValue('1. Papeles de la carga')
    await teacher.getByTestId('use-new-title').fill(CLASS)
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve(SHOTS, '90-usar-un-tema-en-una-clase.jpg'), type: 'jpeg', quality: 82 })
    await teacher.getByTestId('use-add').click()
    const toast = teacher.locator('.toast', { hasText: `Se agregaron 2 secciones a «${CLASS}»` })
    await expect(toast).toBeVisible()

    // Una sola sección (o un término del glosario) también: va a la misma clase, que ya es la primera de la lista.
    const card = teacher.getByTestId('article-card').filter({ hasText: 'Bahía' })
    await card.getByTestId('article-use').click()
    await expect(teacher.getByTestId('use-what')).toContainText(`1 entrada · pág. 8 de «${NAME}»`)
    await expect(teacher.getByTestId('use-class').locator('option:checked')).toHaveText(CLASS)
    await teacher.getByTestId('use-add').click()
    await expect(teacher.locator('.toast', { hasText: `Se agregó 1 entrada a «${CLASS}»` })).toBeVisible()

    // El mismo tema otra vez en la misma parte: avisa y no lo repite.
    await topic.getByTestId('group-use').click()
    await expect(teacher.getByTestId('use-already')).toHaveText('Todo esto ya está en esa parte de la clase.')
    await expect(teacher.getByTestId('use-add')).toBeDisabled()
    await teacher.getByTestId('modal-close').click()

    // En la clase, cada elemento dice de qué manual y de qué página del PDF sale.
    const cls = ((await invoke(teacher, 'classes.list', {})) as { id: string; title: string }[]).find((c) => c.title === CLASS)!
    await goTo(teacher, `/clases/${cls.id}`)
    await expect(teacher.getByText(`${NAME} · pág. 4`)).toBeVisible()
    await expect(teacher.getByText(`${NAME} · pág. 5`)).toBeVisible()
    await expect(teacher.getByText(`${NAME} · pág. 8`)).toBeVisible()
    const detail = (await invoke(teacher, 'classes.get', { id: cls.id })) as { blocks: { kind: string; items: { article: { title: string } | null }[] }[] }
    const used = detail.blocks.find((b) => b.items.length)!
    expect(used.kind).toBe('content')
    expect(used.items.map((i) => i.article?.title)).toEqual(['El permiso de la carga', 'La póliza de la carga', 'Bahía'])
    // Los avisos se cierran para que no tapen la pantalla siguiente.
    const closers = teacher.getByRole('button', { name: 'Cerrar aviso' })
    while (await closers.count()) await closers.first().click()
  })

  test('6. Al armar la clase: se busca una palabra o se toma un tema, con un adelanto del texto y su página', async () => {
    const cls = ((await invoke(teacher, 'classes.list', {})) as { id: string; title: string }[]).find((c) => c.title === CLASS)!
    await goTo(teacher, `/clases/${cls.id}`)
    await teacher.getByTestId('add-article').first().click()
    await expect(teacher.getByTestId('tab-articles-pick')).toHaveAttribute('aria-pressed', 'true')
    // Empieza en el manual, por los temas de su índice; cada entrada trae un adelanto y su página.
    const topics = teacher.getByTestId('pick-topic')
    await expect(topics.filter({ hasText: '2. Rodar con la carga' })).toContainText('2 secciones · págs. 6 a 7')
    await expect(topics.filter({ hasText: 'Glosario' })).toContainText('7 entradas · pág. 8')
    // Los temas llegan cerrados (son muchos en un manual de verdad); se abre el que interesa.
    await expect(teacher.getByTestId('pick-article')).toHaveCount(0)
    await topics.filter({ hasText: '2. Rodar con la carga' }).locator('.pick-topic-fold').click()
    await expect(teacher.getByTestId('pick-article')).toHaveCount(2)
    const distance = teacher.getByTestId('pick-article').filter({ hasText: 'Distancia de la carga' })
    await expect(distance).toContainText('Se deja una distancia de ejemplo con el vehículo de adelante.')
    await expect(distance.getByTestId('pick-article-page')).toHaveText('pág. 6')

    // «Usar todo el tema» marca sus dos secciones.
    await topics.filter({ hasText: '2. Rodar con la carga' }).getByTestId('pick-topic-all').click()
    await expect(teacher.getByTestId('picker-add')).toContainText('Agregar 2')
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve(SHOTS, '91-manual-como-diccionario.jpg'), type: 'jpeg', quality: 82 })

    // Buscar una palabra del texto, sin tildes ni mayúsculas: muestra el trozo donde aparece, resaltado.
    const found = teacher.getByTestId('pick-article')
    await teacher.getByTestId('picker-search').fill('AL ANOCHECER')
    await expect(found).toHaveCount(1)
    await expect(found).toContainText('Sección 2.2 · Luces de la carga')
    await expect(found.getByTestId('pick-article-hit')).toHaveText('Las luces de ejemplo se encienden al anochecer.')
    await expect(found.locator('mark')).toHaveText('al anochecer')
    await expect(found.locator('input')).toBeChecked()
    // Al buscar se ven solo las entradas encontradas: no se ofrece «Usar todo el tema».
    await expect(teacher.getByTestId('pick-topic-all')).toHaveCount(0)
    // Y como en un diccionario: «desvio» encuentra el término «Desvío» con su definición y su página.
    await teacher.getByTestId('picker-search').fill('desvio')
    await expect(found).toHaveCount(1)
    await expect(found).toContainText('Desvío')
    await expect(found).toContainText('Camino de ejemplo cuando la vía está cerrada.')
    await expect(found.getByTestId('pick-article-page')).toHaveText('pág. 8')
    await found.locator('input').check()
    await expect(teacher.getByTestId('picker-add')).toContainText('Agregar 3')
    await teacher.getByTestId('picker-add').click()
    await expect(teacher.getByText(`${NAME} · pág. 6`)).toBeVisible()
    await expect(teacher.getByText(`${NAME} · pág. 7`)).toBeVisible()
    const detail = (await invoke(teacher, 'classes.get', { id: cls.id })) as { blocks: { items: { article: { title: string } | null }[] }[] }
    const titles = detail.blocks.flatMap((b) => b.items.map((i) => i.article?.title))
    expect(titles).toEqual(expect.arrayContaining(['Distancia de la carga', 'Luces de la carga', 'Desvío']))
  })

  test('7. En clase, la pantalla de alumnos dice de qué manual y de qué página del PDF sale el texto', async () => {
    const cls = ((await invoke(teacher, 'classes.list', {})) as { id: string; title: string }[]).find((c) => c.title === CLASS)!
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'article')
    // Lo primero de la clase es lo que se agregó a su primera parte: la sección 2.1, de la página 6.
    await expect(audience.getByTestId('article-source')).toHaveText(`${NAME} · pág. 6`)
    await expect(stage).toContainText('Sección 2.1')
    await expect(stage).toContainText('Se deja una distancia de ejemplo con el vehículo de adelante.')
    await audience.waitForTimeout(300)
    await audience.screenshot({ path: resolve(SHOTS, '92-alumnos-seccion-con-su-pagina.jpg'), type: 'jpeg', quality: 82 })
    await invoke(teacher, 'classroom.next')
    await expect(audience.getByTestId('article-source')).toHaveText(`${NAME} · pág. 7`)
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })
})
