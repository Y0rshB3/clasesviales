// El guion que la aplicación inyecta en la ventana del navegador de la clase
// (src-tauri/js/aula-nav.js), probado DE VERDAD en Chromium, el motor de WebView2,
// sobre páginas de prueba locales. No usa el puente ni la aplicación: Playwright lo
// inyecta en cada documento y en cada marco (como `initialization_script_for_all_frames`)
// y la prueba le habla igual que el anfitrión: `__aulaNav(clave, 'poll', estado)`.
//
// Las páginas son las de la prueba de humo (tools/humo-navegador/sitio), servidas aquí en
// dos orígenes: 127.0.0.1 (la página) y localhost (el reproductor de «otro sitio»).
import { test, expect, type Frame, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { existsSync, readFileSync } from 'node:fs'
import { extname, join, resolve, sep } from 'node:path'

const SITIO = resolve('tools/humo-navegador/sitio')
const VIDEO = readFileSync(resolve('crates/aula-core/demo/video-pare.webm'))
const CLAVE = 'clave-de-prueba'
const AGENTE = readFileSync(resolve('src-tauri/js/aula-nav.js'), 'utf8').replace('__AULA_NAV_CLAVE__', CLAVE)
const PUERTO = 11996
const PUERTO_MARCO = 11997
const SITE = `http://127.0.0.1:${PUERTO}`
const TIPOS: Record<string, string> = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript' }
const CSP_ESTRICTA = "default-src 'self'; style-src 'self'; script-src 'self' 'unsafe-inline'; media-src 'self'; require-trusted-types-for 'script'"

// Lo que el anfitrión le pide al guion en cada consulta.
type Estado = { hold?: boolean; sound?: boolean; cinema?: boolean; clicker?: boolean; play?: number }
type Video = { t: number; d: number | null; paused: boolean; ended: boolean; muted: boolean; vol: number; inFrame?: boolean }
type Leido = {
  doc: string
  url: string
  hold: boolean
  sound: boolean
  cinema: boolean
  end: [boolean, number]
  editing: boolean
  played: number
  playing: number
  scroll: number
  video: Video | null
  keys: string[]
}

function sitio(): Server {
  return createServer((req, res) => {
    const ruta = (req.url ?? '/').split('?')[0]
    const esVideo = ruta === '/video.webm'
    const archivo = join(SITIO, ruta)
    if (!esVideo && (!archivo.startsWith(SITIO + sep) || !existsSync(archivo))) {
      res.statusCode = 404
      return res.end('no existe')
    }
    const datos = esVideo ? VIDEO : readFileSync(archivo)
    res.setHeader('Content-Type', esVideo ? 'video/webm' : (TIPOS[extname(archivo)] ?? 'application/octet-stream'))
    res.setHeader('Accept-Ranges', 'bytes')
    res.setHeader('Cache-Control', 'no-store')
    if (ruta === '/estricta.html') res.setHeader('Content-Security-Policy', CSP_ESTRICTA)
    const m = /bytes=(\d+)-(\d*)/.exec(req.headers.range ?? '')
    if (m) {
      const desde = Number(m[1])
      const hasta = Math.min(m[2] ? Number(m[2]) : datos.length - 1, datos.length - 1)
      res.statusCode = 206
      res.setHeader('Content-Range', `bytes ${desde}-${hasta}/${datos.length}`)
      return res.end(datos.subarray(desde, hasta + 1))
    }
    res.end(datos)
  })
}

test.describe.serial('Guion del navegador de la clase (aula-nav.js) en Chromium', () => {
  let page: Page
  let servidores: Server[] = []
  const errores: string[] = []
  // Lo último que pidió el «anfitrión»: se repite en cada consulta, como hace el de verdad.
  let pedido: Estado = {}

  /** Una consulta como la del anfitrión: manda el estado y lee el de la página (con las teclas). */
  const consultar = async (cambios: Estado = {}): Promise<Leido> => {
    pedido = { ...pedido, ...cambios }
    return JSON.parse(await page.evaluate(([k, s]) => (window as any).__aulaNav(k, 'poll', s), [CLAVE, pedido] as const))
  }
  const ordenar = (metodo: string, args: object = {}) => page.evaluate(([k, m, a]) => (window as any).__aulaNav(k, m, a), [CLAVE, metodo, args] as const)
  /** Consulta cada 250 ms (como el anfitrión) hasta que se cumpla la condición. */
  const hasta = async (condicion: (s: Leido) => boolean, cambios: Estado = {}, ms = 8000): Promise<Leido> => {
    const fin = Date.now() + ms
    let s = await consultar(cambios)
    while (!condicion(s) && Date.now() < fin) {
      await page.waitForTimeout(250)
      s = await consultar()
    }
    expect(condicion(s), `estado: ${JSON.stringify(s)}`).toBe(true)
    return s
  }
  const abrir = async (ruta: string) => {
    pedido = {}
    errores.length = 0
    await page.goto(SITE + ruta)
  }
  const marco = (): Frame => {
    const f = page.frames().find((x) => x.url().includes(`localhost:${PUERTO_MARCO}`))
    expect(f, 'el marco del reproductor de otro sitio').toBeTruthy()
    return f as Frame
  }
  const videoDelMarco = () =>
    marco().evaluate(() => {
      const v = document.getElementById('v') as HTMLVideoElement | null
      return v ? { t: v.currentTime, paused: v.paused, muted: v.muted, vol: v.volume, ancho: Math.round(v.getBoundingClientRect().width), alto: Math.round(v.getBoundingClientRect().height), vw: innerWidth, vh: innerHeight } : null
    })
  const medidas = (id: string) =>
    page.evaluate((i) => {
      const b = (document.getElementById(i) as HTMLElement).getBoundingClientRect()
      const visible = (x: string) => (document.getElementById(x) ? getComputedStyle(document.getElementById(x) as HTMLElement).visibility : 'no-existe')
      return { ancho: Math.round(b.width), alto: Math.round(b.height), vw: innerWidth, vh: innerHeight, aviso: visible('aviso'), cab: visible('cab') }
    }, id)

  test.beforeAll(async ({ browser }) => {
    servidores = [sitio(), sitio()]
    await new Promise<void>((r) => servidores[0].listen(PUERTO, '127.0.0.1', () => r()))
    await new Promise<void>((r) => servidores[1].listen(PUERTO_MARCO, '127.0.0.1', () => r()))
    const contexto = await browser.newContext({ viewport: { width: 1280, height: 720 } })
    // Igual que la aplicación: antes que los guiones de la página, en la página y en sus marcos.
    await contexto.addInitScript(AGENTE)
    page = await contexto.newPage()
    page.on('console', (m) => {
      if (m.type() === 'error' && !/404|favicon/.test(m.text())) errores.push(m.text())
    })
    page.on('pageerror', (e) => errores.push('pageerror ' + e.message))
  })

  test.afterAll(async () => {
    await page?.context().close()
    for (const s of servidores) s.close()
  })

  for (const [nombre, ruta] of [
    ['página normal', '/incrustado.html'],
    ['página con CSP estricta (sin estilos en línea, con Trusted Types)', '/estricta.html'],
  ] as const) {
    test(`video que arranca solo con sonido: retenido, callado y «solo el video» · ${nombre}`, async () => {
      await abrir(ruta)
      await page.waitForTimeout(1500)
      // Recién cargada y sin que la aplicación diga nada: ni suena ni avanza.
      let s = JSON.parse(await ordenar('state')) as Leido
      expect(s.hold).toBe(true)
      expect(s.video, 'la página tiene un video').toBeTruthy()
      expect(s.video!.paused).toBe(true)
      expect(s.video!.t).toBeLessThan(0.2)
      expect(s.video!.muted).toBe(true)

      // «Solo para mí»: se reproduce, pero sin sonido; la página no puede quitar el silencio.
      s = await hasta((x) => !!x.video && !x.video.paused && x.video.t > 0.4, { hold: false, sound: false })
      expect(s.video!.muted).toBe(true)
      await page.evaluate(() => ((document.getElementById('v') as HTMLVideoElement).muted = false))
      await page.waitForTimeout(300)
      expect((await consultar()).video!.muted).toBe(true)

      // «Mostrar a los alumnos» en modo «solo el video»: con sonido y llenando la ventana.
      s = await hasta((x) => !!x.video && !x.video.muted && x.cinema, { sound: true, cinema: true })
      expect(s.video!.paused).toBe(false)
      const g = await medidas('v')
      expect([g.ancho, g.alto]).toEqual([g.vw, g.vh])
      expect(g.aviso).toBe('hidden')
      expect(g.cab).toBe('hidden')

      // Órdenes del profesor.
      await ordenar('video', { a: 'pause' })
      await ordenar('video', { a: 'seek', v: 8 })
      await ordenar('video', { a: 'volume', v: 0.3 })
      s = await hasta((x) => !!x.video && x.video.paused && Math.abs(x.video.t - 8) < 0.5)
      expect(s.video!.vol).toBeCloseTo(0.3, 2)
      await ordenar('video', { a: 'seek_by', v: -3 })
      await hasta((x) => !!x.video && Math.abs(x.video.t - 5) < 0.5)
      await ordenar('video', { a: 'play' })
      await hasta((x) => !!x.video && !x.video.paused && x.video.t > 5.3)

      // Tecla B (retener): pausado, callado y sin avanzar. Al soltar, sigue donde iba y con sonido.
      const a = await hasta((x) => !!x.video && x.video.paused, { hold: true, sound: false })
      await page.waitForTimeout(600)
      const b = await consultar()
      expect(b.video!.t).toBe(a.video!.t)
      expect(b.video!.muted).toBe(true)
      s = await hasta((x) => !!x.video && !x.video.paused && !x.video.muted, { hold: false, sound: true })
      expect(s.video!.t).toBeGreaterThanOrEqual(a.video!.t)
      expect(s.video!.t).toBeLessThan(a.video!.t + 3)

      // «Solo el video» se puede quitar: la página vuelve a verse entera.
      await hasta((x) => !x.cinema, { cinema: false })
      expect((await medidas('v')).aviso).toBe('visible')

      // El guion no rompe la página: ni errores de consola ni avisos de su CSP.
      expect(errores).toEqual([])
      if (ruta === '/estricta.html') expect(await page.evaluate(() => (window as any).csp)).toEqual([])
    })
  }

  test('reproductor que no crea el video hasta pulsar su botón: «Reproducir» da un solo clic', async () => {
    await abrir('/clic.html')
    // La orden llega con el estado (número de orden), como cuando la página todavía está cargando.
    const s = await hasta((x) => !!x.video && !x.video.paused && x.played === 1, { hold: false, sound: true, cinema: true, play: 1 })
    expect(s.video!.muted).toBe(false)
    expect(s.cinema).toBe(true)
    await page.waitForTimeout(1500)
    await consultar()
    expect(await page.evaluate(() => (window as any).clics)).toBe(1)
  })

  test('al terminar en modo «solo el video», nada más arranca solo hasta que el profesor lo pida', async () => {
    await abrir('/lista.html')
    await hasta((x) => !!x.video && !x.video.paused, { hold: false, sound: true, cinema: true, play: 1 })
    await ordenar('video', { a: 'seek', v: 10.6 })
    // La página intenta seguir sola dos veces (repetir el video y arrancar «el siguiente»).
    await expect.poll(async () => (await consultar(), page.evaluate(() => (window as any).siguientes)), { timeout: 10_000 }).toBeGreaterThanOrEqual(2)
    await page.waitForTimeout(800)
    const s = await consultar()
    expect(s.end[0]).toBe(true)
    expect(s.playing).toBe(0)
    const v = await page.evaluate(() => {
      const principal = document.getElementById('v') as HTMLVideoElement
      const otro = document.getElementById('otro') as HTMLVideoElement
      return { principal: principal.paused, otro: otro.paused, tiempoOtro: otro.currentTime }
    })
    expect(v).toEqual({ principal: true, otro: true, tiempoOtro: 0 })
    // «Reproducir» (orden nueva del profesor) lo vuelve a arrancar.
    const otra = await hasta((x) => !!x.video && !x.video.paused && !x.end[0] && x.played === 2, { play: 2 })
    expect(otra.video!.t).toBeLessThan(3) // desde el principio
    expect(await page.evaluate(() => (document.getElementById('otro') as HTMLVideoElement).paused)).toBe(true)
  })

  test('sin «solo el video», una lista sí puede seguir sola (es una página normal)', async () => {
    await abrir('/lista.html')
    await hasta((x) => !!x.video && !x.video.paused, { hold: false, sound: true, cinema: false, play: 1 })
    await ordenar('video', { a: 'seek', v: 10.6 })
    await expect.poll(async () => (await consultar(), page.evaluate(() => (window as any).siguientes)), { timeout: 10_000 }).toBeGreaterThanOrEqual(1)
    const s = await hasta((x) => x.playing >= 1)
    expect(s.end[0]).toBe(false)
  })

  test('teclas del presentador y de emergencia con el foco dentro de la página', async () => {
    await abrir('/larga.html')
    await consultar({ hold: false, sound: true, clicker: true })
    await page.mouse.click(640, 500)
    await page.keyboard.press('b')
    await page.keyboard.press('PageDown')
    await page.keyboard.press('PageUp')
    await page.keyboard.press('.')
    let s = await consultar()
    expect(s.keys).toEqual(['blank', 'next', 'prev', 'blank'])
    expect(s.scroll).toBe(0) // AvPág no desplazó la página: la consume el guion
    expect((await consultar()).keys).toEqual([]) // cada tecla se entrega una sola vez

    // Al escribir en un campo, la b y el punto se escriben y no ocultan nada.
    await page.click('#campo')
    await page.keyboard.type('bebé.')
    s = await consultar()
    expect(s.keys).toEqual([])
    expect(s.editing).toBe(true)
    expect(await page.inputValue('#campo')).toBe('bebé.')

    // «Solo para mí»: AvPág / RePág son del profesor y desplazan la página; B sigue ocultando.
    await page.evaluate(() => (document.activeElement as HTMLElement).blur())
    await consultar({ sound: false, clicker: false })
    await page.mouse.click(640, 500)
    await page.keyboard.press('PageDown')
    await page.keyboard.press('b')
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(100)
    expect((await consultar()).keys).toEqual(['blank'])

    // La página no puede fingir teclas del presentador ni dar órdenes sin la clave.
    await consultar({ clicker: true })
    const sinClave = await page.evaluate(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'PageDown', bubbles: true }))
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'b', bubbles: true }))
      return (window as any).__aulaNav('otra-clave', 'poll', { hold: true })
    })
    expect(sinClave).toBeNull()
    s = await consultar()
    expect(s.keys).toEqual([])
    expect(s.hold).toBe(false)
  })

  test('una sola vista: enlaces, window.open y diálogos', async () => {
    await abrir('/larga.html')
    await consultar({ hold: false, sound: true })
    const antes = page.context().pages().length
    await page.click('#blank')
    await page.waitForURL(/via=blank/)
    expect(page.context().pages().length).toBe(antes)
    await page.goBack()
    await page.click('#abrir')
    await page.waitForURL(/via=open/)
    expect(page.context().pages().length).toBe(antes)

    // Los diálogos no bloquean (ni aparecen): alert, confirm, prompt, imprimir.
    let dialogos = 0
    page.on('dialog', (d) => {
      dialogos++
      void d.dismiss()
    })
    expect(await page.evaluate(() => [typeof alert('x'), confirm('¿seguro?'), prompt('nombre'), typeof print()])).toEqual(['undefined', true, null, 'undefined'])

    // Una página con «¿salir de la página?» no retiene a la aplicación.
    await abrir('/salir.html')
    await page.click('#b') // gesto real: sin él, el motor ni siquiera preguntaría
    await page.goto(SITE + '/pagina2.html')
    await expect(page).toHaveTitle('PAGINA 2')
    expect(dialogos).toBe(0)
  })

  test('botones de Mi pantalla: subir y bajar, rueda y clic por coordenadas', async () => {
    await abrir('/larga.html')
    await consultar({ hold: false, sound: true })
    await ordenar('scroll', { v: 0.85 })
    await expect.poll(() => page.evaluate(() => window.scrollY), { timeout: 5000 }).toBeGreaterThan(0.8 * 720 - 20)
    await ordenar('scroll', { v: -0.85 })
    await expect.poll(() => page.evaluate(() => window.scrollY), { timeout: 5000 }).toBeLessThan(20)
    await page.waitForTimeout(600) // que termine el desplazamiento suave
    await page.evaluate(() => window.scrollTo(0, 0))
    await ordenar('wheel', { x: 0.5, y: 0.5, v: 300 })
    await expect.poll(() => page.evaluate(() => [window.scrollY, (window as any).ruedas])).toEqual([300, 1])
    await page.evaluate(() => window.scrollTo(0, 0))
    const c = await page.evaluate(() => {
      const r = (document.getElementById('boton') as HTMLElement).getBoundingClientRect()
      return { x: (r.left + r.width / 2) / innerWidth, y: (r.top + r.height / 2) / innerHeight }
    })
    expect(await ordenar('click', c)).toBe('BUTTON')
    await expect(page.locator('#boton')).toHaveText('CLIC 1')
    await expect(page.locator('#trusted')).toHaveText('false') // clic sintético
  })

  test('reproductor de otro sitio dentro de un marco: retener, sonido, órdenes, teclas y clics', async () => {
    await abrir(`/marcos.html?sitio=localhost&puerto=${PUERTO_MARCO}`)
    await expect.poll(() => page.frames().some((f) => f.url().includes(`localhost:${PUERTO_MARCO}`))).toBe(true)
    await marco().waitForSelector('#v')
    await page.waitForTimeout(1500)
    // Sin órdenes: el video del marco (que arranca solo) no avanza.
    let v = await videoDelMarco()
    expect(v!.paused).toBe(true)
    expect(v!.t).toBeLessThan(0.2)

    // «Solo para mí»: el estado baja al marco; el video se reproduce sin sonido y la página
    // principal informa ese video como suyo.
    let s = await hasta((x) => !!x.video && x.video.inFrame === true && !x.video.paused, { hold: false, sound: false })
    expect(s.video!.muted).toBe(true)
    expect((await videoDelMarco())!.muted).toBe(true)

    // Clic por coordenadas sobre un botón que está dentro del marco.
    const caja = await page.evaluate(() => {
      const r = (document.getElementById('marco') as HTMLElement).getBoundingClientRect()
      return { x: r.left, y: r.top }
    })
    const boton = await marco().evaluate(() => {
      const r = (document.getElementById('boton') as HTMLElement).getBoundingClientRect()
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 }
    })
    expect(await ordenar('click', { x: (caja.x + boton.x) / 1280, y: (caja.y + boton.y) / 720 })).toBe('marco')
    await expect.poll(() => marco().evaluate(() => (window as any).n)).toBe(1)

    // Teclas con el foco dentro del marco: suben a la página principal y el reproductor no las ve.
    await consultar({ clicker: true, sound: true })
    await page.mouse.click(caja.x + 200, caja.y + 100)
    await page.keyboard.press('b')
    await page.keyboard.press('PageDown')
    await expect.poll(async () => (await consultar()).keys.length, { timeout: 3000 }).toBeGreaterThan(0)
    expect(await marco().evaluate(() => (window as any).teclas)).toEqual([])
    // (se leyeron en la consulta anterior: se comprueba el orden con otra tanda)
    await page.keyboard.press('PageUp')
    await page.keyboard.press('.')
    await expect.poll(async () => (await consultar()).keys, { timeout: 3000 }).toEqual(['prev', 'blank'])
    // Al escribir en un campo del marco no se oculta nada, y la página principal lo sabe.
    await marco().click('#campo')
    await page.keyboard.type('bebe.')
    await expect.poll(async () => (await consultar()).editing, { timeout: 3000 }).toBe(true)
    expect((await consultar()).keys).toEqual([])
    expect(await marco().inputValue('#campo')).toBe('bebe.')

    // Mostrado en modo «solo el video»: el marco llena la ventana y, dentro, el video llena el marco.
    s = await hasta((x) => x.cinema && !!x.video && !x.video.muted, { sound: true, cinema: true })
    await expect.poll(async () => { const m = await videoDelMarco(); return m && m.ancho === m.vw && m.alto === m.vh }).toBe(true)
    const g = await medidas('marco')
    expect([g.ancho, g.alto]).toEqual([g.vw, g.vh])
    expect(g.cab).toBe('hidden')
    expect(await marco().evaluate(() => getComputedStyle(document.getElementById('barra') as HTMLElement).visibility)).toBe('hidden')

    // Órdenes de video: llegan al marco.
    await ordenar('video', { a: 'pause' })
    await ordenar('video', { a: 'seek', v: 5 })
    await ordenar('video', { a: 'volume', v: 0.4 })
    await expect.poll(async () => { const m = await videoDelMarco(); return m!.paused && Math.abs(m!.t - 5) < 0.5 && Math.abs(m!.vol - 0.4) < 0.01 }).toBe(true)
    await hasta((x) => !!x.video && !x.video.paused && x.played === 3, { play: 3 })
    expect((await videoDelMarco())!.paused).toBe(false)

    // Tecla B: también retiene dentro del marco; al soltar, sigue con sonido.
    await consultar({ hold: true, sound: false })
    await expect.poll(async () => (await videoDelMarco())!.paused).toBe(true)
    await consultar({ hold: false, sound: true })
    await expect.poll(async () => { const m = await videoDelMarco(); return !m!.paused && !m!.muted }).toBe(true)
    expect(errores).toEqual([])
  })

  test('reproductor con botón dentro de un marco de otro sitio: el clic de arranque baja al marco', async () => {
    await abrir(`/marcos.html?grande=1&sitio=localhost&puerto=${PUERTO_MARCO}&pagina=reproductor-clic.html`)
    const s = await hasta((x) => !!x.video && x.video.inFrame === true && !x.video.paused && x.played === 1, { hold: false, sound: true, cinema: true, play: 1 }, 10_000)
    expect(s.video!.muted).toBe(false)
    await page.waitForTimeout(1500)
    await consultar()
    expect(await marco().evaluate(() => (window as any).clics)).toBe(1)
  })

  test('el documento anterior no recibe órdenes mientras carga el nuevo', async () => {
    await abrir('/incrustado.html')
    const s = await consultar({ hold: true })
    // El anfitrión pidió otra dirección: hasta que conteste otro documento, este no obedece.
    const viejo = JSON.parse(await page.evaluate(([k, d]) => (window as any).__aulaNav(k, 'poll', { hold: false, sound: true, play: 9 }, d), [CLAVE, s.doc] as const))
    expect(viejo).toEqual({ doc: s.doc, old: true })
    const sigue = JSON.parse(await ordenar('state')) as Leido
    expect(sigue.hold).toBe(true)
    expect(sigue.video!.paused).toBe(true)
  })
})
