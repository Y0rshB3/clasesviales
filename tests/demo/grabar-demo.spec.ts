// Graba la demostración completa de Aula Digital (modo demostración):
// Mi pantalla (profesor), Pantalla de alumnos (proyector) y dos celulares.
// Al final, scripts/compose-demo-video.mjs arma un solo video con subtítulos.
//
//   npm run demo:video
import { test, expect, devices, type Browser, type BrowserContext, type Locator, type Page } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'

const OUT = resolve('tmp-demo/grabacion')
const TEACHER = { width: 1440, height: 900 }
const AUDIENCE = { width: 1280, height: 720 }
const PHONE = devices['Pixel 7'].viewport

// Puntero y teclas visibles en la grabación (Playwright no dibuja el mouse).
const POINTER = (touch: boolean) => `(() => {
  if (window.__demoPointer) return
  window.__demoPointer = true
  const add = () => {
    const touch = ${touch}
    const arrow = document.createElement('div')
    arrow.innerHTML = '<svg width="30" height="30" viewBox="0 0 24 24"><path d="M4 2 L4 20 L9 15.5 L12.5 22.5 L15.8 21 L12.3 14 L19 14 Z" fill="#0f172a" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>'
    Object.assign(arrow.style, { position: 'fixed', left: '-60px', top: '-60px', zIndex: 2147483647, pointerEvents: 'none', display: touch ? 'none' : 'block' })
    const ring = document.createElement('div')
    Object.assign(ring.style, { position: 'fixed', width: '44px', height: '44px', marginLeft: '-22px', marginTop: '-22px', borderRadius: '50%', border: '4px solid #f59e0b', background: 'rgba(245,158,11,.25)', zIndex: 2147483646, pointerEvents: 'none', opacity: '0' })
    const key = document.createElement('div')
    Object.assign(key.style, { position: 'fixed', right: '28px', bottom: '28px', padding: '12px 22px', background: 'rgba(15,23,42,.9)', color: '#fff', font: '700 26px Inter, system-ui, sans-serif', borderRadius: '14px', zIndex: 2147483647, pointerEvents: 'none', opacity: '0', transition: 'opacity .25s' })
    document.documentElement.append(arrow, ring, key)
    addEventListener('mousemove', (e) => { arrow.style.left = e.clientX - 4 + 'px'; arrow.style.top = e.clientY - 2 + 'px' }, true)
    addEventListener('pointerdown', (e) => {
      ring.style.transition = 'none'; ring.style.left = e.clientX + 'px'; ring.style.top = e.clientY + 'px'
      ring.style.transform = 'scale(.5)'; ring.style.opacity = '1'
      requestAnimationFrame(() => requestAnimationFrame(() => { ring.style.transition = 'transform .5s, opacity .5s'; ring.style.transform = 'scale(1.5)'; ring.style.opacity = '0' }))
    }, true)
    const names = { ArrowRight: 'Tecla  →', ArrowLeft: 'Tecla  ←', b: 'Tecla  B', B: 'Tecla  B' }
    let t
    addEventListener('keydown', (e) => {
      if (!names[e.key]) return
      key.textContent = names[e.key]; key.style.opacity = '1'
      clearTimeout(t); t = setTimeout(() => (key.style.opacity = '0'), 1100)
    }, true)
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', add)
  else add()
})()`

const phoneIdle = (name: string) => `<!doctype html><html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"></head>
<body style="margin:0;height:100vh;display:grid;place-items:center;background:#f1f5f9;font-family:Inter,system-ui,sans-serif;color:#334155;text-align:center">
<div><svg width="70" height="70" viewBox="0 0 24 24" fill="none" stroke="#1d4ed8" stroke-width="1.6"><rect x="6" y="2" width="12" height="20" rx="2.5"/><line x1="11" y1="18" x2="13" y2="18"/></svg>
<h2 style="margin:14px 0 6px;color:#0f172a">Celular de ${name}</h2><p style="margin:0;font-size:17px">Esperando el código<br>de la clase…</p></div></body></html>`

type Caption = { t: number; title: string; sub: string }

test('Demostración de Aula Digital', async ({ browser }) => {
  rmSync(OUT, { recursive: true, force: true })
  mkdirSync(OUT, { recursive: true })
  const captions: Caption[] = []
  const starts: Record<string, number> = {}
  const t0 = Date.now()
  const now = () => (Date.now() - t0) / 1000

  async function context(b: Browser, name: string, opts: Parameters<Browser['newContext']>[0], touch: boolean) {
    const size = opts!.viewport!
    const ctx = await b.newContext({ ...opts, recordVideo: { dir: resolve(OUT, name), size } })
    await ctx.addInitScript(POINTER(touch))
    starts[name] = now()
    const page = await ctx.newPage()
    page.on('pageerror', (e) => console.log(`[${name}] error:`, e.message))
    return { ctx, page }
  }

  const teacherC = await context(browser, 'profesor', { viewport: TEACHER, deviceScaleFactor: 1, locale: 'es-ES' }, false)
  const audienceC = await context(browser, 'proyector', { viewport: AUDIENCE, deviceScaleFactor: 1 }, false)
  const anaC = await context(browser, 'celular-ana', { ...devices['Pixel 7'], locale: 'es-ES' }, true)
  const luisC = await context(browser, 'celular-luis', { ...devices['Pixel 7'], locale: 'es-ES' }, true)
  const contexts: BrowserContext[] = [teacherC.ctx, audienceC.ctx, anaC.ctx, luisC.ctx]
  const teacher = teacherC.page
  const audience = audienceC.page
  const phones = [anaC.page, luisC.page]

  const say = (title: string, sub = '') => captions.push({ t: now(), title, sub })
  const pause = (ms: number) => teacher.waitForTimeout(ms)
  async function point(page: Page, target: Locator) {
    await target.scrollIntoViewIfNeeded()
    const box = await target.boundingBox()
    if (!box) return
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 22 })
    await page.waitForTimeout(300)
  }
  async function click(page: Page, target: Locator) {
    await point(page, target)
    await target.click()
  }
  async function key(k: string, wait = 1700) {
    await teacher.keyboard.press(k)
    await pause(wait)
  }

  // Preparación: cada ventana en su lugar.
  await audience.goto('/audience.html')
  await phones[0].setContent(phoneIdle('Ana'))
  await phones[1].setContent(phoneIdle('Luis'))
  await teacher.goto('/')
  await expect(teacher.getByTestId('welcome')).toBeVisible()
  await teacher.mouse.move(700, 450)
  await pause(1200)

  // 1. Bienvenida → demostración.
  say('Aula Digital del Profesor', 'Prepare y dicte sus clases teóricas desde un solo lugar, sin Internet.')
  await pause(3500)
  say('La demostración trae todo listo para probar', 'Clases, preguntas y resultados de ejemplo. Al salir, se borra sola.')
  await click(teacher, teacher.getByTestId('welcome-demo'))
  await expect(teacher.getByTestId('demo-banner')).toBeVisible()
  await pause(3000)
  await click(teacher, teacher.getByTestId('continue-card').getByRole('button', { name: 'Preparar' }))
  await expect(teacher.getByTestId('class-editor')).toBeVisible()
  await pause(1200)

  // 2. Editor.
  say('La clase se divide en partes con sus minutos', 'Diapositivas, PDF, video y preguntas. La barra muestra si el tiempo cuadra.')
  await point(teacher, teacher.getByTestId('timebar'))
  await pause(2500)
  await teacher.mouse.wheel(0, 520)
  await pause(2200)
  await teacher.mouse.wheel(0, 700)
  await pause(2200)
  await teacher.mouse.wheel(0, -1400)
  await pause(800)

  // 3. Iniciar: el proyector espera.
  say('Al iniciar, el proyector queda en espera', 'Los alumnos no ven nada hasta que el profesor pulse «Mostrar».')
  await click(teacher, teacher.getByTestId('editor-start'))
  await click(teacher, teacher.getByTestId('group-label'))
  await teacher.getByTestId('group-label').pressSequentially('Grupo de la tarde', { delay: 70 })
  await pause(500)
  await click(teacher, teacher.getByTestId('confirm-start'))
  await expect(teacher.getByTestId('classroom')).toBeVisible()
  const stage = audience.getByTestId('audience-stage')
  await expect(stage).toHaveAttribute('data-stage', 'standby')
  await pause(3200)

  // 4. Mostrar: notas privadas solo en Mi pantalla.
  say('Mi pantalla muestra las notas privadas', 'El proyector muestra solo la diapositiva. Las notas nunca llegan a los alumnos.')
  await click(teacher, teacher.getByTestId('show-first'))
  await expect(stage).toHaveAttribute('data-stage', 'slide')
  await point(teacher, teacher.getByTestId('slide-notes-private'))
  await pause(3500)

  // 5. Avanzar.
  say('Se avanza con las flechas o con el presentador', 'Diapositivas hechas dentro de la aplicación: ideas clave, imágenes y comparaciones.')
  await key('ArrowRight', 2200)
  await key('ArrowRight', 2200)
  await key('ArrowRight', 2400)

  // 6. Tecla B.
  say('La tecla B oculta el proyector al instante', 'Y la misma tecla lo vuelve a mostrar.')
  await key('b', 2600)
  await key('b', 1800)
  await key('ArrowRight', 2200)
  await key('ArrowRight', 2200)
  await key('ArrowRight', 2000)

  // 7. PDF.
  say('También PDF, eligiendo qué páginas mostrar', 'Y los PowerPoint se convierten solos al agregarlos.')
  await key('ArrowRight', 2400)
  await key('ArrowRight', 2400)

  // 8. Video.
  say('Videos que se controlan desde Mi pantalla', 'Reproducir, pausar o adelantar sin tocar el proyector.')
  await key('ArrowRight', 1200)
  await expect(stage).toHaveAttribute('data-stage', 'video')
  await click(teacher, teacher.getByTestId('video-toggle'))
  await pause(7000)

  // 9. Celulares: unirse.
  say('Preguntas con el celular, por el WiFi del aula', 'El proyector muestra un código QR y un número de 4 dígitos.')
  await click(teacher, teacher.getByTestId('start-live'))
  await expect(stage).toHaveAttribute('data-stage', 'join')
  const pin = (await audience.getByTestId('join-pin').innerText()).trim()
  const state = await teacher.evaluate(async () =>
    (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: 'classroom.state', args: {} }) })).json(),
  )
  await pause(2500)
  say('Los alumnos entran con su nombre', 'Sin instalar nada y sin Internet: solo el navegador del celular.')
  for (const [i, name] of ['Ana', 'Luis'].entries()) {
    const phone = phones[i]
    await phone.goto(`http://127.0.0.1:${state.live.port}/?pin=${pin}`)
    await phone.locator('#name').click()
    await phone.locator('#name').pressSequentially(name, { delay: 120 })
    await phone.waitForTimeout(400)
    await phone.getByRole('button', { name: 'Entrar' }).click()
    await expect(phone.locator('#v-wait')).toBeVisible()
    await pause(900)
  }
  await expect(stage).toContainText('2 conectados')
  await pause(1500)

  // 10. Pregunta.
  say('El profesor envía la pregunta', 'Aparece a la vez en el proyector y en cada celular.')
  await click(teacher, teacher.getByTestId('plan-item-3-0'))
  await pause(900)
  await click(teacher, teacher.getByTestId('launch'))
  await expect(stage).toHaveAttribute('data-stage', 'question')
  for (const p of phones) await expect(p.locator('#v-question')).toBeVisible()
  await pause(2500)
  say('Cada alumno responde en su celular', 'Mi pantalla muestra quién respondió; el proyector, solo cuántos.')
  await phones[0].locator('.opt').nth(0).click()
  await pause(1600)
  await phones[1].locator('.opt').nth(1).click()
  await expect(teacher.getByTestId('answered-count')).toContainText('Respondieron 2 de 2')
  await pause(3000)

  // 11. Resultados y revelar.
  say('Primero los totales, sin nombres', 'Nadie queda expuesto frente al curso.')
  await click(teacher, teacher.getByTestId('close-answers'))
  await click(teacher, teacher.getByTestId('show-results'))
  await pause(3200)
  say('Al revelar, cada celular dice si acertó', 'Con la explicación de la respuesta correcta.')
  await click(teacher, teacher.getByTestId('reveal'))
  await expect(phones[0].locator('#r-title')).toHaveText('¡Correcto!')
  await pause(4500)

  // 12. Terminar.
  say('Al terminar, la clase queda guardada', 'Con el porcentaje de aciertos de cada pregunta, para repasar lo que costó.')
  await click(teacher, teacher.getByTestId('end-class'))
  await click(teacher, teacher.getByTestId('confirm-end'))
  await expect(teacher.getByTestId('sessions')).toBeVisible()
  await teacher.mouse.move(900, 500, { steps: 15 })
  await pause(4500)

  // 13. Salir de la demostración: se borra todo.
  say('Al salir de la demostración, todo se borra', 'La aplicación queda limpia, lista para las clases del profesor.')
  await click(teacher, teacher.getByTestId('demo-exit'))
  await pause(2200)
  await click(teacher, teacher.getByTestId('demo-confirm-exit'))
  await expect(teacher.getByTestId('welcome')).toBeVisible()
  await teacher.mouse.move(700, 600, { steps: 15 })
  await pause(3500)
  say('Aula Digital del Profesor', 'Todo en español · Funciona sin Internet · Para Windows')
  await pause(3500)
  const end = now()

  for (const c of contexts) await c.close()
  const video = async (p: Page) => (await p.video()!.path())
  const manifest = {
    duration: end,
    captions,
    videos: {
      profesor: { path: await video(teacher), start: starts.profesor },
      proyector: { path: await video(audience), start: starts.proyector },
      ana: { path: await video(phones[0]), start: starts['celular-ana'] },
      luis: { path: await video(phones[1]), start: starts['celular-luis'] },
    },
    sizes: { teacher: TEACHER, audience: AUDIENCE, phone: PHONE },
  }
  const file = resolve(OUT, 'grabacion.json')
  writeFileSync(file, JSON.stringify(manifest, null, 2))
  execFileSync('node', ['scripts/compose-demo-video.mjs', file], { stdio: 'inherit' })
})
