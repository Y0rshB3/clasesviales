// Recorrido completo de un profesor: preparar una clase de 90 min, proyectarla,
// hacer preguntas con celulares (simulados) y revisar los resultados.
// Cada paso guarda una captura en docs/capturas/.
import { test, expect, devices, type Browser, type BrowserContext, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { existsSync, mkdirSync, statSync } from 'node:fs'
import { resolve } from 'node:path'
import { IMAGE, PDF, VIDEO, goTo } from './fixtures'

const SHOTS = resolve('docs/capturas')
mkdirSync(SHOTS, { recursive: true })

async function shot(page: Page, name: string, opts: { clearToasts?: boolean } = {}) {
  if (opts.clearToasts) await page.locator('.toast').first().waitFor({ state: 'detached', timeout: 9000 }).catch(() => {})
  await page.waitForTimeout(350)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

async function pick(page: Page, paths: string[]) {
  await page.evaluate((p) => {
    const w = window as unknown as { __AULA_TEST__?: Record<string, unknown> }
    w.__AULA_TEST__ = { ...(w.__AULA_TEST__ ?? {}), pickFiles: () => p }
  }, paths)
}

async function setHook(page: Page, key: string, value: string) {
  await page.evaluate(([k, v]) => {
    const w = window as unknown as { __AULA_TEST__?: Record<string, unknown> }
    w.__AULA_TEST__ = { ...(w.__AULA_TEST__ ?? {}), [k]: v }
  }, [key, value])
}

test.describe.serial('Aula Digital · recorrido del profesor', () => {
  let browser: Browser
  let teacher: Page
  let audience: Page
  let audienceCtx: BrowserContext
  const phones: Page[] = []
  let livePort = 0
  let pin = ''

  test.beforeAll(async ({ browser: b }) => {
    browser = b
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, locale: 'es-ES' })
    teacher = await ctx.newPage()
    teacher.on('pageerror', (e) => console.log('[profesor] error:', e.message))
    audienceCtx = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })
    audience = await audienceCtx.newPage()
    audience.on('pageerror', (e) => console.log('[alumnos] error:', e.message))
  })

  test('1. Bienvenida y primera clase', async () => {
    await teacher.goto('/')
    await expect(teacher.getByTestId('welcome')).toBeVisible()
    await expect(teacher.getByText('Se detectaron 2 pantallas')).toBeVisible()
    await shot(teacher, '01-bienvenida')
    await teacher.getByTestId('welcome-next').click()
    await teacher.getByTestId('welcome-class').fill('Señalización vial')
    await teacher.getByTestId('welcome-next').click()
    await teacher.getByTestId('welcome-finish').click()
    await expect(teacher.getByTestId('class-editor')).toBeVisible()
    await expect(teacher.getByTestId('editor-title')).toHaveValue('Señalización vial')
    // Plantilla de 90 minutos: 7 partes que suman 90.
    await expect(teacher.getByTestId('timebar')).toContainText('Total planificado: 1 h 30 min de 1 h 30 min')
    await expect(teacher.locator('[data-testid^="block-"]')).toHaveCount(7)
  })

  test('2. Armar la clase: archivos, preguntas pegadas y notas', async () => {
    // Presentación en "Tema principal, parte 1" (bloque 1).
    await teacher.getByTestId('block-1').click({ position: { x: 5, y: 5 } })
    await pick(teacher, [PDF])
    await teacher.getByTestId('quick-import').click()
    await expect(teacher.getByTestId('item-1')).toContainText('Señalización vial presentación')
    await expect(teacher.getByTestId('item-1')).toContainText('6 páginas')
    // Páginas 1 a 3 en la parte 1.
    await teacher.getByTestId('item-1').getByLabel('Hasta la página').fill('3')
    await teacher.getByTestId('item-1').getByLabel('Hasta la página').press('Enter')

    // Video en el bloque 2.
    await teacher.getByTestId('block-2').click({ position: { x: 5, y: 5 } })
    await pick(teacher, [VIDEO])
    await teacher.getByTestId('quick-import').click()
    await expect(teacher.getByTestId('item-2')).toContainText('Glorietas')

    // Misma presentación (páginas 4 a 6) en la parte 2 (bloque 4) desde la biblioteca.
    await teacher.getByTestId('block-4').getByTestId('add-material').click()
    await teacher.getByRole('dialog').locator('label', { hasText: 'Señalización vial presentación' }).click()
    await teacher.getByTestId('picker-add').click()
    await teacher.getByTestId('item-4').getByLabel('Desde la página').fill('4')
    await teacher.getByTestId('item-4').getByLabel('Desde la página').press('Enter')

    // Imagen en el cierre (bloque 6).
    await teacher.getByTestId('block-6').click({ position: { x: 5, y: 5 } })
    await pick(teacher, [IMAGE])
    await teacher.getByTestId('quick-import').click()
    await expect(teacher.getByTestId('item-6')).toContainText('Señal de pare')

    // Preguntas pegadas desde Word en "Preguntas con celular" (bloque 5).
    await teacher.getByTestId('block-5').getByTestId('add-question').click()
    await teacher.getByRole('dialog').getByRole('button', { name: 'Pegar preguntas' }).click()
    await teacher.getByTestId('paste-area').fill(`1. ¿Qué forma tiene la señal de PARE?
a) Círculo
*b) Octágono
c) Triángulo
d) Rombo
Explicación: Su forma octagonal permite reconocerla incluso de espaldas.

2. ¿Qué indica una señal preventiva?
a) Una prohibición
*b) Un peligro adelante
c) Un servicio cercano
Explicación: Las preventivas advierten riesgos para que el conductor reduzca la velocidad.

3. ¿Se puede adelantar sobre una línea continua?
a) Sí
*b) No`)
    await expect(teacher.getByTestId('paste-preview')).toContainText('Octágono')
    await shot(teacher, '04-pegar-preguntas')
    await teacher.getByTestId('paste-create').click()
    await expect(teacher.getByTestId('item-5')).toHaveCount(3)

    // Nota privada en la parte 1.
    await teacher.getByTestId('block-1').getByRole('button', { name: /Notas privadas/ }).click()
    await teacher.getByTestId('notes-1').fill('NOTA PRIVADA: contar el ejemplo del semáforo intermitente.')
    await teacher.waitForTimeout(900)
    await teacher.evaluate(() => document.querySelector('.main')?.scrollTo(0, 0))
    await shot(teacher, '03-editor-clase', { clearToasts: true })
  })

  test('3. Normativa, materiales, preguntas e inicio', async () => {
    await goTo(teacher, '/normativa')
    await teacher.getByTestId('new-source').click()
    await teacher.getByTestId('source-name').fill('Fuente de ejemplo (reemplazar por la norma oficial)')
    await teacher.getByTestId('save-source').click()
    await teacher.getByTestId('new-article').click()
    await teacher.getByTestId('article-number').fill('1')
    await teacher.getByTestId('article-title').fill('Artículo de ejemplo')
    await teacher.getByTestId('article-text').fill('Texto de ejemplo. Aquí el profesor pega el texto copiado de la fuente oficial vigente.')
    await teacher.getByTestId('save-article').click()
    await expect(teacher.getByTestId('article-card')).toContainText('Pendiente de validación')
    await shot(teacher, '05-normativa')

    await goTo(teacher, '/materiales')
    await expect(teacher.locator('[data-testid^="resource-"]')).toHaveCount(3)
    await teacher.waitForTimeout(800)
    await shot(teacher, '06-materiales')

    await goTo(teacher, '/preguntas')
    await expect(teacher.getByTestId('question-card')).toHaveCount(3)
    await shot(teacher, '07-preguntas')

    await goTo(teacher, '/')
    await expect(teacher.getByTestId('continue-card')).toContainText('Señalización vial')
    // «Para empezar»: ya hay una clase y preguntas; faltan el manual y dictar la clase.
    const steps = teacher.getByTestId('first-steps')
    await expect(steps.getByTestId('first-steps-count')).toHaveText('2 de 4 listos')
    await expect(steps.getByTestId('first-step-manual')).toHaveAttribute('data-done', 'false')
    await expect(steps.getByTestId('first-step-class')).toHaveAttribute('data-done', 'true')
    await expect(steps.getByTestId('first-step-questions')).toHaveAttribute('data-done', 'true')
    await expect(steps.getByTestId('first-step-teach')).toHaveAttribute('data-done', 'false')
    await shot(teacher, '02-inicio')

    // «Traer el manual» lleva directo a elegir el PDF.
    await steps.getByTestId('first-step-manual-go').click()
    await expect(teacher.getByTestId('law-pick-pdf')).toBeVisible()
    await expect(teacher.getByRole('dialog')).toContainText('manual de conducción')
    await teacher.getByRole('dialog').getByRole('button', { name: 'Cancelar' }).click()

    // Se puede quitar de Inicio (y deshacer); queda guardado.
    await goTo(teacher, '/')
    await teacher.getByTestId('first-steps-hide').click()
    await expect(teacher.getByTestId('first-steps')).toHaveCount(0)
    await teacher.reload()
    await expect(teacher.getByTestId('continue-card')).toBeVisible()
    await expect(teacher.getByTestId('first-steps')).toHaveCount(0)
    await teacher.evaluate(() =>
      fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: 'settings.update', args: { patch: { firstStepsHidden: false } } }) }),
    )
    await teacher.reload()
    await expect(teacher.getByTestId('first-steps')).toBeVisible()
  })

  test('4. Iniciar la clase: el proyector empieza en espera', async () => {
    await audience.goto('/audience.html')
    await teacher.getByTestId('start-next').click()
    await teacher.getByTestId('group-label').fill('Grupo mañana')
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await expect(teacher.getByTestId('projector-chip')).toContainText('Pantalla 2')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'standby')
    await expect(stage).toContainText('Señalización vial')
    await expect(stage).toContainText('Grupo mañana')
    await shot(teacher, '08-modo-clase-inicio')
    await shot(audience, '09-alumnos-espera')
  })

  test('5. Presentación: Mi pantalla con notas, proyector sin ellas', async () => {
    await teacher.getByTestId('show-first').click()
    await teacher.getByTestId('next').click()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'pdf')
    await expect(teacher.getByTestId('page-label')).toContainText('Diapositiva 1 de 3')
    await teacher.keyboard.press('ArrowRight')
    await teacher.keyboard.press('ArrowRight')
    await expect(teacher.getByTestId('page-label')).toContainText('Diapositiva 3 de 3')
    await expect(teacher.getByTestId('private-notes')).toContainText('NOTA PRIVADA')
    await audience.waitForTimeout(700)
    // Privacidad: el proyector no contiene notas ni nombres de archivo.
    const text = await audience.locator('body').innerText()
    expect(text).not.toContain('NOTA PRIVADA')
    expect(text).not.toContain('.pdf')
    await shot(teacher, '10-modo-clase-presentacion')
    await shot(audience, '11-alumnos-presentacion')
  })

  test('6. Botón de emergencia (B)', async () => {
    await teacher.keyboard.press('b')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'standby')
    await expect(stage).not.toContainText('Señalización')
    await expect(teacher.getByTestId('hidden-badge')).toBeVisible()
    await shot(teacher, '12-pantalla-oculta')
    await teacher.keyboard.press('b')
    await expect(stage).toHaveAttribute('data-stage', 'pdf')
  })

  test('7. Video y pausa con cuenta regresiva', async () => {
    await teacher.keyboard.press('ArrowRight')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'video')
    await teacher.getByTestId('video-toggle').click()
    await expect(teacher.getByTestId('video-toggle')).toContainText('Pausar')
    await audience.waitForTimeout(2000)
    const playing = await audience.locator('video').evaluate((v: HTMLVideoElement) => !v.paused && v.currentTime > 0.5)
    expect(playing).toBe(true)
    await shot(audience, '13-alumnos-video')
    await teacher.keyboard.press('ArrowRight')
    await expect(stage).toHaveAttribute('data-stage', 'countdown')
    await expect(audience.getByTestId('countdown')).toContainText(/0[45]:\d\d/)
    await shot(audience, '14-alumnos-pausa')
  })

  test('8. Preguntas con celular: unirse con el código QR', async () => {
    await teacher.getByTestId('start-live').click()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'join')
    pin = (await audience.getByTestId('join-pin').innerText()).trim()
    expect(pin).toMatch(/^\d{4}$/)
    const state = await teacher.evaluate(async () => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: 'classroom.state', args: {} }) })).json())
    livePort = state.live.port
    await shot(audience, '15-alumnos-codigo-qr')
    for (const name of ['Ana', 'Beto', 'Carla']) {
      const ctx = await browser.newContext({ ...devices['Pixel 7'], locale: 'es-ES' })
      const phone = await ctx.newPage()
      await phone.goto(`http://127.0.0.1:${livePort}/?pin=${pin}`)
      await expect(phone.locator('#pin')).toHaveValue(pin)
      await phone.locator('#name').fill(name)
      if (name === 'Ana') await shot(phone, '16-celular-unirse')
      await phone.getByRole('button', { name: 'Entrar' }).click()
      await expect(phone.locator('#v-wait')).toBeVisible()
      phones.push(phone)
    }
    await shot(phones[0], '17-celular-esperando')
    await expect(audience.getByTestId('audience-stage')).toContainText('3 conectados')
  })

  test('9. Enviar la pregunta, responder y revelar', async () => {
    // Ir a la primera pregunta (bloque 5) desde el plan.
    await teacher.getByTestId('plan-item-5-0').click()
    await teacher.getByTestId('launch').click()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'question')
    for (const p of phones) await expect(p.locator('#v-question')).toBeVisible()
    await shot(phones[0], '18-celular-pregunta')
    // Ana y Beto aciertan (B), Carla no (A).
    await phones[0].locator('.opt').nth(1).click()
    await phones[1].locator('.opt').nth(1).click()
    await phones[2].locator('.opt').nth(0).click()
    await expect(phones[0].locator('#q-status')).toContainText('Respuesta enviada')
    await expect(teacher.getByTestId('answered-count')).toContainText('Respondieron 3 de 3')
    await expect(stage).toContainText('3 de 3 respondieron')
    // Privacidad: sin nombres ni respuesta correcta en el proyector antes de revelar.
    const before = await audience.locator('body').innerText()
    for (const n of ['Ana', 'Beto', 'Carla', 'Su forma octagonal']) expect(before).not.toContain(n)
    await expect(audience.locator('.q-opt--correct')).toHaveCount(0)
    await shot(audience, '19-alumnos-pregunta')
    await shot(teacher, '20-profesor-respuestas')

    await teacher.getByTestId('close-answers').click()
    await teacher.getByTestId('show-results').click()
    await expect(stage.locator('.q-count').first()).toBeVisible()
    await expect(audience.locator('.q-opt--correct')).toHaveCount(0)
    await shot(audience, '21-alumnos-resultados')

    await teacher.getByTestId('reveal').click()
    await expect(audience.locator('.q-opt--correct')).toHaveCount(1)
    await expect(stage).toContainText('Su forma octagonal')
    await expect(phones[0].locator('#r-title')).toHaveText('¡Correcto!')
    await expect(phones[2].locator('#r-title')).toHaveText('Esta vez no')
    await shot(audience, '22-alumnos-revelado')
    await shot(phones[0], '23-celular-correcto')
    await shot(phones[2], '24-celular-incorrecto')
  })

  test('10. Se desconecta el proyector y la clase sigue', async () => {
    await teacher.evaluate(() =>
      fetch('/test/monitors', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify([{ id: 'portatil', name: 'Pantalla 1 · 1920×1080 (portátil)', width: 1920, height: 1080, x: 0, y: 0, scale: 1, primary: true, isMainWindow: true }]),
      }),
    )
    await expect(teacher.getByText('Se desconectó el proyector.')).toBeVisible()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await shot(teacher, '25-proyector-desconectado')
    // Se vuelve a conectar.
    await teacher.evaluate(() =>
      fetch('/test/monitors', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify([
          { id: 'portatil', name: 'Pantalla 1 · 1920×1080 (portátil)', width: 1920, height: 1080, x: 0, y: 0, scale: 1, primary: true, isMainWindow: true },
          { id: 'proyector', name: 'Pantalla 2 · 1920×1080 (proyector)', width: 1920, height: 1080, x: 1920, y: 0, scale: 1, primary: false, isMainWindow: false },
        ]),
      }),
    )
    await teacher.getByRole('button', { name: 'Volver a proyectar' }).click()
    await teacher.getByRole('button', { name: /Pantalla 2/ }).click()
    await expect(teacher.getByTestId('projector-chip')).toBeVisible()
    // Al volver, el proyector empieza oculto hasta que el profesor decida.
    await expect(audience.getByTestId('audience-stage')).toHaveAttribute('data-stage', 'standby')
  })

  test('11. Terminar la clase y ver resultados', async () => {
    await teacher.getByTestId('end-class').click()
    await teacher.getByTestId('confirm-end').click()
    await expect(teacher.getByTestId('sessions')).toBeVisible()
    await expect(teacher.getByTestId('activity-result').first()).toContainText('67 %')
    await expect(audience.getByTestId('audience-stage')).toHaveAttribute('data-stage', 'standby')
    await expect(phones[0].locator('#v-bye')).toBeVisible()
    await shot(teacher, '26-resultados', { clearToasts: true })
    await shot(phones[0], '27-celular-fin')
    // Exportar a Excel.
    const csv = resolve('tmp-e2e/resultados.csv')
    await setHook(teacher, 'savePath', csv)
    await teacher.getByTestId('export-csv').click()
    await expect.poll(() => existsSync(csv)).toBe(true)
  })

  test('12. Copia de seguridad y tema oscuro', async () => {
    await goTo(teacher, '/ajustes')
    const zip = resolve('tmp-e2e/copia.zip')
    await setHook(teacher, 'savePath', zip)
    await teacher.getByTestId('create-backup').click()
    await expect(teacher.getByText(/Copia guardada/)).toBeVisible()
    expect(statSync(zip).size).toBeGreaterThan(10_000)
    await shot(teacher, '28-ajustes')
    await teacher.getByTestId('theme-dark').click()
    await goTo(teacher, '/clases')
    await expect(teacher.getByTestId('classes')).toBeVisible()
    await shot(teacher, '29-tema-oscuro')
    await goTo(teacher, '/ajustes')
    await teacher.getByRole('button', { name: 'Claro' }).click()
  })

  test('13. Asistente IA con un Ollama simulado (borradores)', async () => {
    // Servidor que imita la API local de Ollama.
    const server: Server = createServer((req, res) => {
      res.setHeader('Content-Type', 'application/json')
      if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'modelo-local' }] }))
      const content = JSON.stringify({
        questions: [
          { question: '¿Qué color de fondo tienen las señales preventivas del material?', options: ['Azul', 'Amarillo', 'Verde', 'Rojo'], correctOptionIndex: 1, explanation: 'Según la diapositiva 4, el fondo es amarillo.' },
          { question: '¿Qué indica una línea continua en el pavimento?', options: ['Se puede adelantar', 'No se debe adelantar', 'Zona de parqueo', 'Fin de vía'], correctOptionIndex: 1, explanation: 'Diapositiva 5 del material.' },
        ],
      })
      res.end(JSON.stringify({ message: { role: 'assistant', content } }))
    })
    await new Promise<void>((r) => server.listen(11999, '127.0.0.1', () => r()))
    try {
      await goTo(teacher, '/ajustes')
      await teacher.getByRole('button', { name: 'Local (Ollama)' }).click()
      const url = teacher.locator('#ia input.input').first()
      await url.fill('http://127.0.0.1:11999')
      await url.press('Enter')
      // Diagnóstico (aparece en el registro de CI si algo falla).
      const diag = await teacher.evaluate(async () => {
        const call = async (cmd: string) =>
          (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd, args: {} }) })).json()
        const s = await call('settings.get')
        return { provider: s.aiProvider, url: s.ollamaUrl, status: await call('ai.status') }
      })
      console.log('[diagnóstico IA]', JSON.stringify(diag))
      // Espera a que se guarde la dirección y aparezcan los modelos de Ollama.
      await expect(async () => {
        await teacher.getByRole('button', { name: 'Probar conexión' }).click()
        await expect(teacher.locator('#ia select')).toBeVisible({ timeout: 1500 })
      }).toPass({ timeout: 20_000 })
      // El modelo se elige solo: el profesor no necesita saber cuál.
      await expect(teacher.locator('#ia select')).toHaveValue('modelo-local')
      await expect(teacher.locator('#ia')).toContainText('IA local lista')
      await goTo(teacher, '/asistente')
      await teacher.getByTestId('ai-goal-questions').click()
      await teacher.getByTestId('ai-topic').fill('Señales preventivas y marcas viales')
      await teacher.getByTestId('ai-run').click()
      await expect(teacher.getByTestId('ai-drafts')).toBeVisible()
      await teacher.getByTestId('ai-drafts').scrollIntoViewIfNeeded()
      await teacher.evaluate(() => document.querySelector('.main')?.scrollBy(0, 260))
      await shot(teacher, '30-asistente-ia', { clearToasts: true })
      await teacher.getByTestId('ai-save').click()
      await goTo(teacher, '/preguntas?estado=draft')
      await expect(teacher.getByTestId('question-card')).toHaveCount(2)
      await expect(teacher.getByTestId('question-card').first()).toContainText('Generada por IA')
    } finally {
      server.close()
    }
  })
})
