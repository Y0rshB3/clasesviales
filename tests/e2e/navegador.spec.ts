// Páginas web y videos de otras plataformas (Facebook, TikTok…) en la pantalla de
// alumnos, manejados desde Mi pantalla, y la navegación libre («Navegador»).
//
// El puente de pruebas no abre ninguna ventana de navegador: anota lo que la
// aplicación le pide (dónde debe estar la página, con qué dirección, qué órdenes) y
// deja simular lo que haría la página (`/test/browser`). Aquí se comprueba la
// interfaz de verdad contra el núcleo de verdad; la ventana real se prueba aparte.
import { test, expect, type Page } from '@playwright/test'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

const SHOTS = resolve('docs/capturas')

const PAGE_URL = 'https://www.runt.gov.co/consulta-ciudadana/vehiculo?placa=ABC123'
const PAGE_TITLE = 'RUNT: consulta por placa'
const FACEBOOK_URL = 'https://www.facebook.com/watch/?v=647537299265662'
const FACEBOOK_TITLE = 'Video: cómo tomar una glorieta'
const YOUTUBE_URL = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ'
const YOUTUBE_TITLE = 'Video de YouTube sobre señales'
/** Título que pone la propia página: es solo para el profesor. */
const SECRET_PAGE_TITLE = 'RUNT · Consulta de vehículos (sesión de Juan Profesor)'
const GOOGLE_SEARCH = 'https://www.google.com/search?q=glorietas&hl=es&safe=active'

/** Lo que nunca debe llegar a la pantalla de alumnos: direcciones, búsquedas ni el título de la página. */
const PRIVATE_FRAGMENTS = ['consulta-ciudadana', 'placa=ABC123', '647537299265662', 'plugins/video.php', 'watch/?v', 'glorietas', 'search?q', 'safe=active', 'Juan Profesor', 'mintransporte']

const screen = (id: string, name: string, x: number, main: boolean) => ({ id, name, width: 1920, height: 1080, x, y: 0, scale: 1, primary: id === 'portatil', isMainWindow: main, nickname: '' })
const TWO_SCREENS = [screen('portatil', 'Pantalla 1 · 1920×1080 (portátil)', 0, true), screen('proyector', 'Pantalla 2 · 1920×1080 (proyector)', 1920, false)]

interface FakeBrowser {
  on: boolean
  want: null | {
    page: null | { epoch: number; nav: number; url: string }
    place: 'hidden' | 'private' | 'projected'
    monitor: string | null
    sound: boolean
    cinema: boolean
    zoom: number
  }
  places: string[]
  commands: { type: string; action?: string; value?: number; pages?: number; x?: number; y?: number; dy?: number }[]
  preflights: string[]
  cleared: number
  previews: number
}

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

/** Maneja el navegador simulado del puente: inyecta avisos de la página, quita Internet, etc. */
async function fake(page: Page, body: object): Promise<FakeBrowser> {
  const r = await page.evaluate(async (b) => {
    const res = await fetch('/test/browser', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(b) })
    return { status: res.status, json: await res.json() }
  }, body)
  expect(r.status, JSON.stringify(r.json)).toBe(200)
  return r.json.browser
}

/** Lo que la aplicación le pidió al navegador de la clase. */
async function asked(page: Page): Promise<FakeBrowser> {
  return page.evaluate(async () => (await (await fetch('/test/state')).json()).browser)
}

async function setScreens(page: Page, list: object[]) {
  await page.evaluate(async (l) => {
    await fetch('/test/monitors', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(l) })
  }, list)
}

async function shot(page: Page, name: string) {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 15_000 })
  await page.waitForTimeout(400)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

test.describe.serial('Páginas web y videos de otras plataformas en la pantalla de alumnos', () => {
  let teacher: Page
  let audience: Page
  /** Todo lo que recibe la pantalla de alumnos (mensajes en vivo y respuestas), para revisar que no trae nada privado. */
  const audienceReceived: string[] = []
  const errors: string[] = []
  let classId = ''
  let pageId = ''
  let facebookId = ''

  const place = () => asked(teacher).then((b) => b.want?.place ?? null)
  const openUrl = () => asked(teacher).then((b) => b.want?.page?.url ?? null)
  const lastCommand = () => asked(teacher).then((b) => b.commands.at(-1) ?? null)
  const stage = () => audience.getByTestId('audience-stage')
  const card = () => audience.getByTestId('web-page-card')
  const controls = () => teacher.getByTestId('browser-controls')

  /** La pantalla de alumnos no muestra ni recibió direcciones, búsquedas ni títulos de página. */
  async function expectAudienceClean() {
    const html = await audience.content()
    const all = [html, ...audienceReceived].join('\n')
    for (const f of PRIVATE_FRAGMENTS) expect(all, `la pantalla de alumnos no debe conocer «${f}»`).not.toContain(f)
  }

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    audience = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    teacher.on('pageerror', (e) => errors.push(`[profesor] ${e.message}`))
    audience.on('pageerror', (e) => errors.push(`[alumnos] ${e.message}`))
    audience.on('websocket', (ws) => ws.on('framereceived', (f) => audienceReceived.push(String(f.payload))))
    audience.on('response', (res) => {
      if (res.url().includes('/api/')) res.text().then((t) => audienceReceived.push(t), () => {})
    })
    await openApp(teacher, '/materiales', { browserEnabled: true })
    await invoke(teacher, 'classroom.end')
    await setScreens(teacher, TWO_SCREENS)
    await invoke(teacher, 'projection.close')
    await fake(teacher, { reset: true, on: true, preflight: 'ok', videoStartMs: 8000 })
  })

  test.afterAll(async () => {
    await invoke(teacher, 'classroom.end')
    await invoke(teacher, 'settings.update', { patch: { browserEnabled: true } })
    await fake(teacher, { reset: true, on: true, preflight: 'ok', videoStartMs: 8000 })
    await setScreens(teacher, TWO_SCREENS)
    await invoke(teacher, 'projection.close')
  })

  test('1. Al agregar un enlace, la aplicación dice cómo se verá', async () => {
    await teacher.getByRole('button', { name: 'Agregar enlace' }).click()
    await expect(teacher.getByTestId('link-intro')).toContainText('Pegue la dirección de un video o de una página web.')
    await expect(teacher.getByTestId('link-intro')).toContainText('se ven dentro de Aula Digital, en la pantalla de alumnos')
    const url = teacher.getByTestId('link-url')
    await url.fill(FACEBOOK_URL)
    await expect(teacher.getByTestId('link-is-video')).toHaveText('Video de Facebook: se verá en la pantalla de alumnos.')
    await url.fill('https://www.tiktok.com/@escuela/video/7301234567890123456')
    await expect(teacher.getByTestId('link-is-video')).toHaveText('Video de TikTok: se verá en la pantalla de alumnos.')
    await url.fill(YOUTUBE_URL)
    await expect(teacher.getByTestId('link-is-video')).toHaveText('Video de YouTube: se verá dentro de la aplicación.')
    // Mientras no es una dirección, no se dice nada.
    await url.fill('runt')
    await expect(teacher.locator('[data-testid="link-is-video"], [data-testid="link-is-page"]')).toHaveCount(0)
    await url.fill(PAGE_URL)
    await expect(teacher.getByTestId('link-is-page')).toHaveText('Página web: se verá en la pantalla de alumnos.')
    await teacher.getByTestId('link-title').fill(PAGE_TITLE)
    await shot(teacher, '72-enlace-pagina-web')
    await teacher.getByRole('button', { name: 'Agregar', exact: true }).click()
    const added = teacher.getByTestId(`resource-${PAGE_TITLE}`)
    await expect(added.getByTestId('link-badge')).toHaveText('Página web · se ve en la app')
    await expect(added).toContainText('Necesita Internet')
  })

  test('2. «Cómo abrirlo»: el profesor puede sacar un enlace de la aplicación y devolverlo', async () => {
    const added = teacher.getByTestId(`resource-${PAGE_TITLE}`)
    await added.getByRole('button', { name: 'Editar enlace' }).click()
    const mode = teacher.getByTestId('link-mode')
    await expect(mode).toHaveValue('auto')
    await expect(mode.locator('option')).toHaveText(['Automático', 'Como video (solo el video)', 'Como página web', 'Fuera de la aplicación (otro navegador)'])
    await mode.selectOption('video')
    await expect(teacher.getByTestId('link-is-video')).toHaveText('Video en línea: se verá en la pantalla de alumnos.')
    await mode.selectOption('external')
    await expect(teacher.getByTestId('link-is-page')).toHaveText('Página web: se abrirá fuera de la aplicación, en otro navegador.')
    await shot(teacher, '73-como-abrir-el-enlace')
    await teacher.getByTestId('link-save').click()
    await expect(added.getByTestId('link-badge')).toHaveText('Página web · se abre en otro navegador')
    const list = (await invoke(teacher, 'resources.list', {})) as { id: string; title: string; linkOpts: { mode: string } | null }[]
    const saved = list.find((r) => r.title === PAGE_TITLE)!
    expect(saved.linkOpts?.mode).toBe('external')
    pageId = saved.id

    // De vuelta a «Automático».
    await added.getByRole('button', { name: 'Editar enlace' }).click()
    await expect(teacher.getByTestId('link-mode')).toHaveValue('external')
    await teacher.getByTestId('link-mode').selectOption('auto')
    await teacher.getByTestId('link-save').click()
    await expect(added.getByTestId('link-badge')).toHaveText('Página web · se ve en la app')
  })

  test('3. Al armar la clase se puede agregar un enlace sin ir a Materiales', async () => {
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase con páginas web', templateId: 'builtin:empty' })
    classId = cls.id
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'resource', refId: pageId })
    await goTo(teacher, `/clases/${classId}`)
    await teacher.getByTestId('add-material').first().click()
    await teacher.getByTestId('picker-link').click()
    await teacher.getByTestId('link-url').fill(FACEBOOK_URL)
    await expect(teacher.getByTestId('link-is-video')).toHaveText('Video de Facebook: se verá en la pantalla de alumnos.')
    await teacher.getByTestId('link-title').fill(FACEBOOK_TITLE)
    await teacher.getByTestId('link-save').click()
    const items = teacher.getByTestId('item-0')
    await expect(items).toHaveCount(2)
    await expect(items.nth(0)).toContainText('Página web · se ve dentro de la app · necesita Internet')
    await expect(items.nth(1)).toContainText(FACEBOOK_TITLE)
    await expect(items.nth(1)).toContainText('Video de Facebook · se ve dentro de la app · necesita Internet')
    const list = (await invoke(teacher, 'resources.list', {})) as { id: string; title: string }[]
    facebookId = list.find((r) => r.title === FACEBOOK_TITLE)!.id
    // Un video de YouTube, para el final.
    const yt = await invoke(teacher, 'resources.addLink', { title: YOUTUBE_TITLE, url: YOUTUBE_URL })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'resource', refId: yt.id })
  })

  test('4. Página web: los alumnos ven una tarjeta y nada se abre hasta «Mostrar a los alumnos»', async () => {
    await audience.goto('/audience.html')
    await goTo(teacher, `/clases/${classId}`, { reload: true })
    await teacher.getByTestId('editor-start').click()
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await expect(teacher.getByTestId('projector-chip')).toBeVisible()
    await teacher.getByTestId('show-first').click()

    // Alumnos: la tarjeta de la aplicación, con el nombre del material.
    await expect(stage()).toHaveAttribute('data-stage', 'web_page')
    await expect(card()).toHaveAttribute('data-state', 'waiting')
    await expect(card()).toContainText(PAGE_TITLE)
    await expect(card()).toContainText('Página web')
    // Mi pantalla: qué es y los tres botones. Todavía no se le pidió nada al navegador.
    await expect(controls()).toHaveAttribute('data-state', 'closed')
    await expect(teacher.getByTestId('browser-status')).toHaveText('Página web: www.runt.gov.co. Necesita Internet.')
    await expect(teacher.getByTestId('browser-show')).toHaveText('Mostrar a los alumnos')
    await expect(teacher.getByTestId('browser-private')).toHaveText('Ver solo yo')
    await expect(teacher.getByTestId('browser-external')).toHaveText('Abrir en otro navegador')
    expect((await asked(teacher)).want?.page ?? null).toBeNull()
    await shot(teacher, '74-pagina-web-en-clase')
    await shot(audience, '75-alumnos-tarjeta-pagina-web')

    await teacher.getByTestId('browser-show').click()
    await expect.poll(place).toBe('projected')
    const want = (await asked(teacher)).want!
    expect(want.page?.url).toBe(PAGE_URL)
    expect(want.monitor).toBe('proyector')
    expect(want.sound).toBe(true)
    expect(want.cinema).toBe(false)
    await expect(card()).toHaveAttribute('data-state', 'showing')
    await expect(controls()).toHaveAttribute('data-state', 'shown')

    // Mi pantalla: primero la tarjeta «Los alumnos están viendo…».
    await fake(teacher, { event: { type: 'status', value: { url: PAGE_URL, title: SECRET_PAGE_TITLE, loading: false, canBack: false, canForward: false } } })
    const mirrorCard = teacher.getByTestId('browser-mirror-card')
    await expect(mirrorCard).toContainText('Los alumnos están viendo:')
    await expect(mirrorCard).toContainText(SECRET_PAGE_TITLE)
    await expect(mirrorCard).toContainText('www.runt.gov.co')
    await expect(mirrorCard).toContainText('Use los botones de abajo. También puede llevar el ratón a la pantalla de alumnos y hacer clic en la página.')
    // «Atrás» y «Adelante» solo sirven si la página tiene a dónde ir.
    await expect(teacher.getByTestId('browser-back-page')).toBeDisabled()
    await expect(teacher.getByTestId('browser-forward')).toBeDisabled()

    // La pantalla de alumnos no tiene la dirección ni el título de la página.
    const body = await audience.locator('body').innerText()
    expect(body).not.toContain('http')
    expect(body).not.toContain('runt.gov.co')
    await expectAudienceClean()
  })

  test('5. La foto de la página en Mi pantalla: clic y rueda llegan a la página', async () => {
    await fake(teacher, { event: { type: 'preview' } })
    const picture = teacher.getByTestId('browser-preview')
    await expect(picture).toBeVisible()
    await expect.poll(() => picture.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(640)
    await expect(teacher.getByTestId('browser-mirror-caption')).toContainText('Los alumnos están viendo:')
    await expect(teacher.getByTestId('browser-mirror-caption')).toContainText(SECRET_PAGE_TITLE)
    expect((await asked(teacher)).previews).toBeGreaterThan(0)
    // La pantalla de alumnos no puede pedir esa foto.
    expect(await audience.evaluate(() => fetch('/resource/~navegador').then((r) => r.status))).toBe(404)

    // Un clic a un cuarto del ancho y tres cuartos del alto de la foto.
    const rect = await picture.evaluate((i: HTMLImageElement) => {
      const r = i.getBoundingClientRect()
      const scale = Math.min(r.width / i.naturalWidth, r.height / i.naturalHeight)
      const w = i.naturalWidth * scale
      const h = i.naturalHeight * scale
      return { left: r.left + (r.width - w) / 2, top: r.top + (r.height - h) / 2, width: w, height: h }
    })
    await teacher.mouse.click(rect.left + rect.width * 0.25, rect.top + rect.height * 0.75)
    await expect.poll(async () => (await lastCommand())?.type).toBe('click')
    const click = (await lastCommand())!
    expect(click.x).toBeCloseTo(0.25, 2)
    expect(click.y).toBeCloseTo(0.75, 2)

    // El recuadro es un poco más ancho que la página: en la franja de al lado no hay página y no se envía nada.
    const box = (await picture.boundingBox())!
    expect(rect.left - box.x).toBeGreaterThan(8)
    const sent = (await asked(teacher)).commands.length
    await teacher.mouse.click(box.x + 4, box.y + box.height / 2)
    await teacher.waitForTimeout(300)
    expect((await asked(teacher)).commands.length).toBe(sent)

    await teacher.mouse.move(rect.left + rect.width * 0.5, rect.top + rect.height * 0.5)
    await teacher.mouse.wheel(0, 240)
    await expect.poll(async () => (await lastCommand())?.type).toBe('wheel')
    const wheel = (await lastCommand())!
    expect(wheel.x).toBeCloseTo(0.5, 2)
    expect(wheel.y).toBeCloseTo(0.5, 2)
    expect(wheel.dy).toBeGreaterThan(0)
    await shot(teacher, '76-pagina-web-mostrando')

    // Cada foto nueva reemplaza a la anterior.
    const before = (await asked(teacher)).previews
    await fake(teacher, { event: { type: 'preview' } })
    await expect.poll(async () => (await asked(teacher)).previews).toBeGreaterThan(before)
    await expect(picture).toHaveAttribute('src', /~navegador\?r=2$/)
  })

  test('6. Botones de la página: subir, bajar, letra, otra dirección', async () => {
    await teacher.getByTestId('browser-down').click()
    await expect.poll(lastCommand).toEqual({ type: 'scroll', pages: 0.85 })
    await teacher.getByTestId('browser-up').click()
    await expect.poll(lastCommand).toEqual({ type: 'scroll', pages: -0.85 })
    await teacher.getByTestId('browser-reload').click()
    await expect.poll(lastCommand).toEqual({ type: 'reload' })

    const zoom = (await asked(teacher)).want!.zoom
    await teacher.getByTestId('browser-zoom-in').click()
    await expect.poll(async () => (await asked(teacher)).want!.zoom).toBeGreaterThan(zoom)
    await teacher.getByTestId('browser-zoom-out').click()
    await expect.poll(async () => (await asked(teacher)).want!.zoom).toBeCloseTo(zoom, 1)

    // Otra dirección en la misma ventana: no hace falta escribir «https://».
    await teacher.getByTestId('browser-address').fill('www.mintransporte.gov.co/normas')
    await teacher.getByTestId('browser-go').click()
    await expect.poll(openUrl).toBe('https://www.mintransporte.gov.co/normas')
    expect((await asked(teacher)).want!.page!.nav).toBe(2)
    expect(await place()).toBe('projected')
    // La página dice que ya se puede volver atrás.
    await fake(teacher, { event: { type: 'status', value: { url: 'https://www.mintransporte.gov.co/normas', title: 'Normas', canBack: true } } })
    await expect(teacher.getByTestId('browser-back-page')).toBeEnabled()
    await teacher.getByTestId('browser-back-page').click()
    await expect.poll(lastCommand).toEqual({ type: 'back' })

    // Una dirección de la propia aplicación no se abre.
    await teacher.getByTestId('browser-address').fill('http://tauri.localhost/index.html')
    await teacher.getByTestId('browser-go').click()
    await expect(teacher.locator('.toast').filter({ hasText: 'Esa dirección no se puede abrir aquí.' })).toBeVisible()
    expect(await openUrl()).toBe('https://www.mintransporte.gov.co/normas')
    await expectAudienceClean()
  })

  test('7. La tecla B oculta la página al instante y la devuelve', async () => {
    await teacher.keyboard.press('b')
    await expect.poll(place).toBe('hidden')
    expect((await asked(teacher)).want!.sound).toBe(false)
    // La página no se cerró: sigue ahí para cuando se quite «Ocultar pantalla».
    expect(await openUrl()).toBe('https://www.mintransporte.gov.co/normas')
    await expect(stage()).toHaveAttribute('data-stage', 'standby')
    expect((await audience.locator('body').innerText()).trim()).toBe('')
    await expect(teacher.getByTestId('hidden-badge')).toBeVisible()
    await expect(teacher.getByTestId('browser-status')).toContainText('La pantalla de alumnos está oculta.')

    await teacher.keyboard.press('b')
    await expect.poll(place).toBe('projected')
    expect((await asked(teacher)).want!.sound).toBe(true)
    await expect(card()).toHaveAttribute('data-state', 'showing')
    const places = (await asked(teacher)).places
    expect(places.slice(-2)).toEqual(['hidden', 'projected@proyector+sonido'])
  })

  test('8. «Ver solo yo»: la página se abre en la pantalla del profesor y los alumnos no notan nada', async () => {
    await teacher.getByTestId('browser-close').click()
    await expect(controls()).toHaveAttribute('data-state', 'closed')
    await expect.poll(async () => (await asked(teacher)).want?.page ?? null).toBeNull()
    await expect(card()).toHaveAttribute('data-state', 'waiting')
    const htmlBefore = await stage().evaluate((e) => e.outerHTML)
    const receivedBefore = audienceReceived.length

    await teacher.getByTestId('browser-private').click()
    await expect.poll(place).toBe('private')
    const want = (await asked(teacher)).want!
    expect(want.sound).toBe(false)
    expect(want.page?.url).toBe(PAGE_URL)
    await expect(controls()).toHaveAttribute('data-state', 'private')
    await expect(teacher.getByTestId('browser-status')).toHaveText('La página está abierta solo en su pantalla. Los alumnos no la ven.')
    await expect(teacher.getByTestId('browser-show')).toHaveText('Mostrar a los alumnos')
    await expect(teacher.getByTestId('browser-close')).toHaveText('Cerrar la página')
    // La ventana de la página puede tapar esos botones: «Mostrar a los alumnos» también está en la barra de abajo.
    await expect(teacher.getByTestId('browser-show-footer')).toHaveText('Mostrar a los alumnos')
    // Mientras es solo del profesor no hay foto: el recuadro sigue mostrando lo que ven los alumnos.
    await expect(teacher.getByTestId('browser-mirror')).toHaveCount(0)
    await shot(teacher, '77-pagina-web-solo-yo')

    // La pantalla de alumnos no cambió ni recibió nada nuevo.
    await teacher.waitForTimeout(600)
    expect(await stage().evaluate((e) => e.outerHTML)).toBe(htmlBefore)
    expect(audienceReceived.length).toBe(receivedBefore)

    // Lista: ahora sí, a los alumnos (con el botón de la barra de abajo). Y de vuelta a la pantalla del profesor.
    await teacher.getByTestId('browser-show-footer').click()
    await expect.poll(place).toBe('projected')
    await expect(card()).toHaveAttribute('data-state', 'showing')
    await expect(teacher.getByTestId('browser-show-footer')).toHaveCount(0)
    await teacher.getByTestId('browser-bring').click()
    await expect.poll(place).toBe('private')
    // Desde la pantalla del profesor se muestra otra vez con el botón de los controles.
    await teacher.getByTestId('browser-show').click()
    await expect.poll(place).toBe('projected')
    await teacher.getByTestId('browser-bring').click()
    await expect.poll(place).toBe('private')
    expect((await asked(teacher)).want!.sound).toBe(false)
    await expect(card()).toHaveAttribute('data-state', 'waiting')
    // Fue siempre la misma página (misma ventana, sin volver a cargarla).
    expect((await asked(teacher)).want!.page!.nav).toBe(1)
    await teacher.getByTestId('browser-close').click()
    await expect(controls()).toHaveAttribute('data-state', 'closed')
  })

  test('9. Sin Internet: mensaje claro en las dos pantallas y «Reintentar»', async () => {
    await fake(teacher, { preflight: 'offline' })
    await teacher.getByTestId('browser-show').click()
    await expect(controls()).toHaveAttribute('data-state', 'failed')
    await expect(teacher.getByTestId('browser-status')).toHaveText('No hay Internet. Esta página no se puede mostrar ahora.')
    await expect(teacher.getByTestId('browser-retry')).toHaveText('Reintentar')
    await expect(card()).toHaveAttribute('data-state', 'offline')
    await expect(audience.getByTestId('web-page-note')).toHaveText('No hay Internet. Esta página no se puede mostrar ahora.')
    // No se abrió ninguna ventana.
    expect((await asked(teacher)).want?.page ?? null).toBeNull()
    await shot(teacher, '78-pagina-web-sin-internet')
    await shot(audience, '79-alumnos-sin-internet')

    // Sigue sin Internet: el mensaje se queda.
    await teacher.getByTestId('browser-retry').click()
    await expect(teacher.getByTestId('browser-status')).toHaveText('No hay Internet. Esta página no se puede mostrar ahora.')
    // Vuelve Internet.
    await fake(teacher, { preflight: 'ok' })
    await teacher.getByTestId('browser-retry').click()
    await expect.poll(place).toBe('projected')
    await expect(card()).toHaveAttribute('data-state', 'showing')
    await expect(audience.getByTestId('web-page-note')).toHaveCount(0)

    // La página se cierra sola: se oculta y se puede abrir de nuevo.
    await fake(teacher, { event: { type: 'failed', value: 'crashed' } })
    await expect(teacher.getByTestId('browser-status')).toHaveText('La página se cerró sola. Puede abrirla de nuevo.')
    await expect(teacher.getByTestId('browser-retry')).toHaveText('Abrir de nuevo')
    await expect(audience.getByTestId('web-page-note')).toHaveText('Esta página no se pudo abrir.')
    expect(await place()).toBe('hidden')
    await teacher.getByTestId('browser-retry').click()
    await expect.poll(place).toBe('projected')

    // Una página que quiere descargar algo: se avisa una vez.
    await fake(teacher, { event: { type: 'blocked', value: 'download' } })
    await expect(teacher.locator('.toast').filter({ hasText: 'Esta página quiso descargar un archivo. Aula Digital no descarga archivos de Internet.' })).toBeVisible()
  })

  test('10. Avisos de la página: la cierran, pulsan B dentro de ella o se desconecta el proyector', async () => {
    // B con el foco dentro de la página proyectada (lo avisa el navegador de la clase).
    await fake(teacher, { event: { type: 'key', value: 'blank' } })
    await expect.poll(place).toBe('hidden')
    await expect(stage()).toHaveAttribute('data-stage', 'standby')
    await expect(teacher.getByTestId('hidden-badge')).toBeVisible()
    await fake(teacher, { event: { type: 'key', value: 'blank' } })
    await expect.poll(place).toBe('projected')
    await expect(teacher.getByTestId('hidden-badge')).toHaveCount(0)

    // Se desconecta el proyector: la página se oculta y la clase sigue.
    await setScreens(teacher, [TWO_SCREENS[0]])
    await expect(teacher.getByText('Se desconectó el proyector.')).toBeVisible()
    await expect.poll(place).toBe('hidden')
    expect((await asked(teacher)).want!.sound).toBe(false)
    await setScreens(teacher, TWO_SCREENS)
    await teacher.getByRole('button', { name: 'Volver a proyectar' }).click()
    await teacher.getByRole('button', { name: /Pantalla 2/ }).click()
    await expect(teacher.getByTestId('projector-chip')).toBeVisible()
    // Al volver, nada aparece hasta que el profesor quite «Ocultar pantalla».
    await expect(stage()).toHaveAttribute('data-stage', 'standby')
    expect(await place()).toBe('hidden')
    await teacher.getByTestId('blank').click()
    await expect.poll(place).toBe('projected')
    await expect(card()).toHaveAttribute('data-state', 'showing')

    // El profesor cierra la ventana de la página (con la X): todo vuelve al principio.
    await fake(teacher, { event: { type: 'closed' } })
    await expect(controls()).toHaveAttribute('data-state', 'closed')
    await expect(card()).toHaveAttribute('data-state', 'waiting')
    await expect.poll(async () => (await asked(teacher)).want?.page ?? null).toBeNull()
    await expect(teacher.getByTestId('browser-status')).toHaveText('Página web: www.runt.gov.co. Necesita Internet.')
  })

  test('11. Teclas: ↑ y ↓ mueven la página; la caja de la dirección no dispara atajos', async () => {
    await teacher.getByTestId('browser-show').click()
    await expect.poll(place).toBe('projected')
    await teacher.keyboard.press('ArrowDown')
    await expect.poll(lastCommand).toEqual({ type: 'scroll', pages: 0.85 })
    await teacher.keyboard.press('ArrowUp')
    await expect.poll(lastCommand).toEqual({ type: 'scroll', pages: -0.85 })

    // Escribir en la caja: ni oculta (b, punto), ni avanza la clase (flechas), ni mueve la página.
    const commands = (await asked(teacher)).commands.length
    const box = teacher.getByTestId('browser-address')
    await box.click()
    await teacher.keyboard.type('bebe. b')
    await teacher.keyboard.press(' ')
    await expect(box).toHaveValue('bebe. b ')
    // Dentro de la caja las flechas mueven el cursor, como en cualquier campo de texto.
    for (const key of ['ArrowLeft', 'ArrowRight', 'ArrowDown', 'ArrowUp', 'PageDown', 'PageUp']) await teacher.keyboard.press(key)
    await expect(box).toHaveValue('bebe. b ')
    await teacher.waitForTimeout(400)
    await expect(teacher.getByTestId('hidden-badge')).toHaveCount(0)
    await expect(teacher.getByTestId('plan-item-0-0')).toHaveClass(/is-current/)
    expect(await place()).toBe('projected')
    expect((await asked(teacher)).commands.length).toBe(commands)

    // Esc suelta la caja y los atajos vuelven a funcionar.
    await teacher.keyboard.press('Escape')
    await expect(box).not.toBeFocused()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await teacher.keyboard.press('.')
    await expect.poll(place).toBe('hidden')
    await teacher.keyboard.press('.')
    await expect.poll(place).toBe('projected')
  })

  test('12. «Siguiente» con una página mostrada: la página se cierra y sigue la clase', async () => {
    await teacher.getByTestId('next').click()
    await expect.poll(async () => (await asked(teacher)).want?.page ?? null).toBeNull()
    expect((await asked(teacher)).places.at(-1)).toBe('ninguna')
    await expect(teacher.getByTestId('plan-item-0-1')).toHaveClass(/is-current/)
    // Alumnos: la tarjeta del punto siguiente (un video de otra plataforma).
    await expect(card()).toHaveAttribute('data-state', 'waiting')
    await expect(card()).toContainText(FACEBOOK_TITLE)
    await expect(card()).toContainText('Video en línea')
    await expectAudienceClean()
  })

  test('13. Video de Facebook: «Reproducir» lo abre en la pantalla de alumnos, solo el video', async () => {
    await expect(controls()).toHaveAttribute('data-kind', 'video')
    await expect(controls()).toHaveAttribute('data-state', 'closed')
    await expect(teacher.getByTestId('browser-status')).toHaveText('Video de Facebook. Necesita Internet.')
    await expect(teacher.getByTestId('video-toggle')).toHaveText('Reproducir')
    await expect(teacher.getByTestId('browser-private')).toHaveText('Ver solo yo')

    // Para no esperar 8 segundos de verdad.
    await fake(teacher, { videoStartMs: 500 })
    await teacher.getByTestId('video-toggle').click()
    await expect.poll(place).toBe('projected')
    const want = (await asked(teacher)).want!
    expect(want.cinema).toBe(true)
    expect(want.sound).toBe(true)
    expect(want.page!.url).toMatch(/^https:\/\/www\.facebook\.com\/plugins\/video\.php\?href=/)
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'play' })
    await expect(card()).toHaveAttribute('data-state', 'showing')

    // El video no arranca (no llega ningún aviso de la página): se le dice al profesor qué puede hacer.
    const watchdog = teacher.getByTestId('browser-watchdog')
    await expect(watchdog).toContainText('El video no arrancó. Puede ser privado, haber sido borrado o pedir que inicie sesión.')
    await expect(watchdog.getByRole('button', { name: 'Probar de otra forma' })).toBeVisible()
    await expect(watchdog.getByRole('button', { name: 'Ver solo yo' })).toBeVisible()
    await expect(watchdog.getByRole('button', { name: 'Abrir en otro navegador' })).toBeVisible()
    await shot(teacher, '80-video-no-arranco')

    // «Probar de otra forma»: la dirección tal como la pegó el profesor, y vuelve a reproducir.
    await watchdog.getByRole('button', { name: 'Probar de otra forma' }).click()
    await expect.poll(openUrl).toBe(FACEBOOK_URL)
    // De aquí en adelante, la espera de verdad (8 segundos): el aviso no vuelve a salir durante la prueba.
    await fake(teacher, { videoStartMs: 8000 })
    expect((await asked(teacher)).want!.page!.nav).toBe(2)
    await expect.poll(async () => (await asked(teacher)).commands.filter((c) => c.type === 'video' && c.action === 'play').length).toBe(2)
    await expect(watchdog).toHaveCount(0)

    // Ahora sí arranca: la página avisa el avance y aparece la barra.
    await fake(teacher, { event: { type: 'status', value: { url: FACEBOOK_URL, title: 'Facebook', video: { t: 3, d: 60, paused: false, vol: 0.8 } } } })
    await fake(teacher, { event: { type: 'status', value: { url: FACEBOOK_URL, title: 'Facebook', video: { t: 4.2, d: 60, paused: false, vol: 0.8 } } } })
    await expect(teacher.getByTestId('browser-video-time')).toHaveText('0:04 / 1:00')
    await expect.poll(() => teacher.getByTestId('browser-video-bar').evaluate((e: HTMLElement) => parseFloat(e.style.width))).toBeCloseTo(7, 0)
    await expect(teacher.getByTestId('video-toggle')).toHaveText('Pausar')
    await expect(teacher.getByTestId('browser-watchdog')).toHaveCount(0)
    await shot(teacher, '81-video-de-facebook')

    // Se maneja como cualquier otro video.
    await teacher.getByTestId('video-toggle').click()
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'pause' })
    await teacher.getByRole('button', { name: 'Avanzar 10 segundos' }).click()
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'seek_by', value: 10 })
    await teacher.getByRole('button', { name: 'Retroceder 10 segundos' }).click()
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'seek_by', value: -10 })
    await teacher.getByLabel('Volumen').fill('0.5')
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'volume', value: 0.5 })
    // La barra espaciadora también.
    await fake(teacher, { event: { type: 'status', value: { url: FACEBOOK_URL, video: { t: 5, d: 60, paused: true } } } })
    await expect(teacher.getByTestId('video-toggle')).toHaveText('Reproducir')
    await teacher.keyboard.press(' ')
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'play' })

    // «Solo el video» se puede quitar y volver a poner.
    const cinema = teacher.getByTestId('browser-cinema')
    await expect(cinema).toHaveAttribute('aria-checked', 'true')
    await cinema.click()
    await expect.poll(async () => (await asked(teacher)).want!.cinema).toBe(false)
    await expect(cinema).toHaveAttribute('aria-checked', 'false')
    await cinema.click()
    await expect.poll(async () => (await asked(teacher)).want!.cinema).toBe(true)

    // La forma que funcionó queda recordada en el enlace para la próxima clase.
    const list = (await invoke(teacher, 'resources.list', {})) as { id: string; linkOpts: { mode: string; variant: number } | null }[]
    expect(list.find((r) => r.id === facebookId)!.linkOpts).toEqual({ mode: 'auto', variant: 1 })

    // Una página cuyo video no se deja manejar. Recién pulsado «Reproducir» todavía se espera a
    // que arranque: no se dice nada (si no arranca, a los 8 segundos sale el aviso de arriba).
    await fake(teacher, { event: { type: 'status', value: { url: FACEBOOK_URL, title: 'Facebook' } } })
    await expect(teacher.getByRole('button', { name: 'Avanzar 10 segundos' })).toHaveCount(0)
    await teacher.waitForTimeout(3400)
    await expect(teacher.getByTestId('browser-no-video')).toHaveCount(0)
    // El video arrancó y después la página lo dibuja a su manera: se explica y se quitan los botones que no sirven.
    await fake(teacher, { event: { type: 'status', value: { url: FACEBOOK_URL, title: 'Facebook', video: { t: 6.5, d: 60, paused: false } } } })
    await expect(teacher.getByTestId('video-toggle')).toHaveText('Pausar')
    await fake(teacher, { event: { type: 'status', value: { url: FACEBOOK_URL, title: 'Facebook' } } })
    await expect(teacher.getByTestId('browser-no-video')).toHaveText('Este video se maneja en la propia página: use «Ver solo yo» o el ratón en la pantalla de alumnos.')
    await expect(teacher.getByRole('button', { name: 'Avanzar 10 segundos' })).toHaveCount(0)
    await expect(teacher.getByTestId('video-toggle')).toBeVisible()
    await expectAudienceClean()
  })

  test('14. «Navegador»: buscar algo que no estaba preparado', async () => {
    await teacher.getByTestId('browser-adhoc').click()
    const box = teacher.getByTestId('browser-address')
    await expect(box).toBeFocused()
    await expect(teacher.getByTestId('browser-status')).toContainText('Escriba una dirección o lo que quiere buscar.')
    await expect(teacher.getByTestId('browser-quick').getByRole('button')).toHaveText(['Google', 'Google Maps', 'YouTube'])
    // El video que estaba abierto se cerró, y los alumnos siguen viendo la tarjeta del punto actual.
    await expect.poll(async () => (await asked(teacher)).want?.page ?? null).toBeNull()
    await expect(card()).toContainText(FACEBOOK_TITLE)
    await expect(card()).toHaveAttribute('data-state', 'waiting')
    const htmlBefore = await stage().evaluate((e) => e.outerHTML)

    await box.fill('glorietas')
    await box.press('Enter')
    await expect.poll(openUrl).toBe(GOOGLE_SEARCH)
    // Primero solo para el profesor, sin sonido.
    expect(await place()).toBe('private')
    expect((await asked(teacher)).want!.sound).toBe(false)
    await expect(box).not.toBeFocused()
    await expect(teacher.getByTestId('browser-status')).toContainText('La página está abierta solo en su pantalla. Los alumnos no la ven.')
    expect(await stage().evaluate((e) => e.outerHTML)).toBe(htmlBefore)
    await shot(teacher, '82-navegador-busqueda')

    await teacher.getByTestId('browser-show').click()
    await expect.poll(place).toBe('projected')
    // Alumnos: una tarjeta genérica con el nombre del sitio; nunca lo que se buscó.
    await expect(card()).toHaveAttribute('data-state', 'showing')
    await expect(card()).toContainText('Página web')
    await expect(card()).toContainText('www.google.com')
    expect(await audience.locator('body').innerText()).not.toContain(FACEBOOK_TITLE)
    await expectAudienceClean()

    // Un sitio a un clic, en la misma ventana.
    await teacher.getByTestId('browser-quick').getByRole('button', { name: 'Google Maps' }).click()
    await expect.poll(openUrl).toMatch(/^https:\/\/www\.google\.com\/maps/)
    expect(await place()).toBe('projected')

    await teacher.getByTestId('browser-back').click()
    await expect.poll(async () => (await asked(teacher)).want?.page ?? null).toBeNull()
    await expect(card()).toContainText(FACEBOOK_TITLE)
    await expect(controls()).toHaveAttribute('data-kind', 'video')
    await expect(teacher.getByTestId('browser-adhoc')).toBeEnabled()
  })

  test('15. YouTube que no se deja ver incrustado: «Abrir como página»', async () => {
    await teacher.getByTestId('next').click()
    await expect(stage()).toHaveAttribute('data-stage', 'online_video')
    await expect(audience.locator('iframe')).toHaveAttribute('src', /^https:\/\/www\.youtube-nocookie\.com\/embed\/dQw4w9WgXcQ/)
    const button = teacher.getByTestId('open-as-page')
    await expect(button).toHaveText('Abrir como página')
    await button.click()
    await expect.poll(place).toBe('projected')
    const want = (await asked(teacher)).want!
    expect(want.page!.url).toBe(YOUTUBE_URL)
    expect(want.cinema).toBe(true)
    await expect.poll(lastCommand).toEqual({ type: 'video', action: 'play' })
    // Los alumnos ya no tienen el reproductor incrustado: debajo de la página queda la tarjeta.
    await expect(stage()).toHaveAttribute('data-stage', 'web_page')
    await expect(audience.locator('iframe')).toHaveCount(0)
    await expect(card()).toContainText('Video en línea')
    await expect(controls()).toHaveAttribute('data-kind', 'video')
    // Vale solo para esta clase: el enlace guardado no cambió.
    const list = (await invoke(teacher, 'resources.list', {})) as { title: string; linkOpts: { mode: string } | null }[]
    expect(list.find((r) => r.title === YOUTUBE_TITLE)!.linkOpts?.mode ?? 'auto').toBe('auto')
  })

  test('16. Al terminar la clase no queda ninguna página abierta', async () => {
    await teacher.getByTestId('end-class').click()
    await teacher.getByTestId('confirm-end').click()
    await expect.poll(async () => (await asked(teacher)).want?.page ?? null).toBeNull()
    expect((await asked(teacher)).places.at(-1)).toBe('ninguna')
    await expect(stage()).toHaveAttribute('data-stage', 'standby')
    await expectAudienceClean()
  })

  test('17. Ajustes: borrar lo que recuerda el navegador y apagar las páginas web dentro de la aplicación', async () => {
    await goTo(teacher, '/ajustes')
    const section = teacher.getByTestId('browser-settings')
    await expect(section).toContainText('Páginas web en clase')
    await expect(section).toContainText('Mostrar páginas web dentro de la aplicación')
    await expect(section).toContainText('Borra las cuentas abiertas y los avisos aceptados en las páginas web.')
    await expect(teacher.getByTestId('browser-enabled')).toBeChecked()
    await section.scrollIntoViewIfNeeded()
    await shot(teacher, '83-ajustes-paginas-web')

    await teacher.getByTestId('browser-clear').click()
    await expect(teacher.locator('.toast').filter({ hasText: 'el navegador de la clase ya no recuerda' })).toBeVisible()
    expect((await asked(teacher)).cleared).toBe(1)

    // Apagado: todo vuelve a ser como antes de que existiera.
    await teacher.getByTestId('browser-enabled').uncheck()
    await expect.poll(async () => (await invoke(teacher, 'classroom.state')).browserCaps).toBeNull()
    await goTo(teacher, '/materiales')
    await expect(teacher.getByTestId(`resource-${PAGE_TITLE}`).getByTestId('link-badge')).toHaveText('Página web · se abre en otro navegador')
    await expect(teacher.getByTestId(`resource-${YOUTUBE_TITLE}`).getByTestId('link-badge')).toHaveText('Video de YouTube · se ve en la app')
    await teacher.getByRole('button', { name: 'Agregar enlace' }).click()
    await expect(teacher.getByTestId('link-intro')).toContainText('Otras páginas se abren en el navegador.')
    await teacher.getByTestId('link-url').fill(FACEBOOK_URL)
    await expect(teacher.getByTestId('link-is-video')).toHaveText('Video de Facebook: se abrirá fuera de la aplicación, en otro navegador.')
    await teacher.getByRole('button', { name: 'Cancelar' }).click()

    await goTo(teacher, `/clases/${classId}`)
    await teacher.getByTestId('editor-start').click()
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await teacher.getByTestId('show-first').click()
    await expect(stage()).toHaveAttribute('data-stage', 'link')
    await expect(stage()).toContainText('Contenido en línea')
    await expect(teacher.getByTestId('browser-controls')).toHaveCount(0)
    await expect(teacher.getByTestId('browser-adhoc')).toHaveCount(0)
    await teacher.getByRole('button', { name: 'Abrir en el navegador' }).click()
    const opened = await teacher.evaluate(() => (window as unknown as { __AULA_TEST__?: { opened?: string[] } }).__AULA_TEST__?.opened ?? [])
    expect(opened.at(-1)).toBe(PAGE_URL)
    expect((await asked(teacher)).want?.page ?? null).toBeNull()
    await teacher.getByTestId('end-class').click()
    await teacher.getByTestId('confirm-end').click()

    // Encendido otra vez.
    await invoke(teacher, 'settings.update', { patch: { browserEnabled: true } })
    await expect.poll(async () => (await invoke(teacher, 'classroom.state')).browserCaps).not.toBeNull()
  })

  test('18. Ninguna pantalla tuvo errores', async () => {
    expect(errors).toEqual([])
  })
})
