// PowerPoint convertido automáticamente y diapositivas creadas en la app.
import { test, expect, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { resolve } from 'node:path'

const SHOTS = resolve('docs/capturas')
const PPTX = resolve('tests/fixtures/Prioridad de paso.pptx')

async function shot(page: Page, name: string, clearToasts = false) {
  if (clearToasts) await page.locator('.toast').first().waitFor({ state: 'detached', timeout: 10_000 }).catch(() => {})
  await page.waitForTimeout(400)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

test.describe.serial('PowerPoint y diapositivas propias', () => {
  let teacher: Page
  let audience: Page

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    audience = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await teacher.goto('/')
    // Datos de partida si esta prueba corre sola.
    await invoke(teacher, 'settings.update', { patch: { firstRunDone: true } })
    await teacher.reload()
    await expect(teacher.getByTestId('home')).toBeVisible()
  })

  test('1. Agregar un PowerPoint: se convierte solo a PDF', async () => {
    const status = await invoke(teacher, 'converters.status', { refresh: true })
    test.skip(!status.available?.length, 'LibreOffice no está instalado en este equipo')
    await teacher.goto('/#/materiales')
    await expect(teacher.getByTestId('library')).toBeVisible()
    await teacher.evaluate((p) => {
      ;(window as unknown as { __AULA_TEST__: object }).__AULA_TEST__ = { pickFiles: () => p }
    }, [PPTX])
    await teacher.getByTestId('library-add').click()
    await expect(teacher.getByText(/se convirtió con LibreOffice/)).toBeVisible({ timeout: 60_000 })
    const card = teacher.getByTestId('resource-Prioridad de paso')
    await expect(card).toContainText('Desde PowerPoint')
    await expect(card).toContainText('4 págs.')
    await teacher.waitForTimeout(800)
    await shot(teacher, '31-powerpoint-convertido')
  })

  test('2. Crear diapositivas dentro de una clase', async () => {
    await teacher.goto('/#/clases')
    await expect(teacher.getByTestId('classes')).toBeVisible()
    await teacher.getByRole('button', { name: 'Nueva clase' }).first().click()
    await teacher.getByTestId('class-title').fill('Glorietas')
    await teacher.getByTestId('template-builtin:60').click()
    await teacher.getByTestId('create-class').click()
    await expect(teacher.getByTestId('class-editor')).toBeVisible()
    await teacher.getByTestId('block-1').getByTestId('create-slides').click()
    await expect(teacher.getByTestId('slides-editor')).toBeVisible()

    // Portada
    await teacher.getByTestId('slide-title').fill('Glorietas')
    await teacher.getByTestId('slide-body').fill('Clase 4 · Normas de tránsito')
    // Viñetas con nota privada
    await teacher.getByTestId('add-slide-bullets').click()
    await teacher.getByTestId('slide-title').fill('Cómo entrar a una glorieta')
    await teacher.getByTestId('slide-body').fill('Reduzca la velocidad\nCeda el paso a quien ya circula\nUse la direccional al salir')
    await teacher.getByTestId('slide-notes').fill('NOTA PRIVADA: preguntar quién ha manejado en una glorieta.')
    // Comparar
    await teacher.getByTestId('add-slide-compare').click()
    await teacher.getByTestId('slide-title').fill('Correcto e incorrecto')
    await teacher.getByTestId('slide-left').fill('Mirar a la izquierda\nAvanzar despacio')
    await teacher.getByTestId('slide-right').fill('Frenar dentro de la glorieta\nSalir sin avisar')
    // Idea clave
    await teacher.getByTestId('add-slide-big_text').click()
    await teacher.getByTestId('slide-title').fill('Dentro de la glorieta, quien circula tiene la prioridad')
    await expect(teacher.getByTestId('slide-preview')).toContainText('quien circula tiene la prioridad')
    await teacher.getByTestId('slide-thumb-2').click()
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓', { timeout: 10_000 })
    await shot(teacher, '32-editor-diapositivas', true)

    await teacher.getByTestId('theme-light').click()
    await teacher.getByTestId('slide-thumb-1').click()
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓', { timeout: 10_000 })
    await shot(teacher, '33-editor-diapositivas-claro', true)
    await teacher.getByTestId('theme-blue').click()
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓', { timeout: 10_000 })

    await teacher.getByTestId('slides-back').click()
    await expect(teacher.getByTestId('item-1')).toContainText('Diapositivas · 4')
  })

  test('3. Dictar con las diapositivas: notas solo en Mi pantalla', async () => {
    await audience.goto('/audience.html')
    await teacher.getByTestId('editor-start').click()
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await teacher.getByTestId('show-first').click()
    await teacher.getByTestId('next').click()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'slide')
    await expect(stage).toContainText('Glorietas')
    await teacher.keyboard.press('ArrowRight')
    await expect(stage).toContainText('Cómo entrar a una glorieta')
    await expect(teacher.getByTestId('page-label')).toContainText('Diapositiva 2 de 4')
    await expect(teacher.getByTestId('slide-notes-private')).toContainText('NOTA PRIVADA')
    await audience.waitForTimeout(500)
    expect(await audience.locator('body').innerText()).not.toContain('NOTA PRIVADA')
    await shot(teacher, '34-modo-clase-diapositivas')
    await shot(audience, '35-alumnos-diapositiva')
    await teacher.keyboard.press('ArrowRight')
    await expect(stage).toContainText('Correcto e incorrecto')
    await shot(audience, '36-alumnos-comparar')
    await teacher.getByTestId('end-class').click()
    await teacher.getByTestId('confirm-end').click()
  })

  test('4. La IA propone diapositivas (Ollama simulado)', async () => {
    const server: Server = createServer((req, res) => {
      res.setHeader('Content-Type', 'application/json')
      if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'modelo-local' }] }))
      const content = JSON.stringify({
        slides: [
          { layout: 'title', title: 'Uso del cinturón de seguridad', body: 'Clase de repaso' },
          { layout: 'bullets', title: '¿Por qué usarlo?', body: 'Reduce lesiones graves\nEs obligatorio para todos\nTambién en trayectos cortos', notes: 'Pida ejemplos a los alumnos.' },
          { layout: 'big_text', title: 'El cinturón se usa siempre, en todos los asientos', body: '' },
          { layout: 'compare', title: 'Bien y mal', leftTitle: 'Bien', left: 'Sobre la cadera\nCruzando el pecho', rightTitle: 'Mal', right: 'Bajo el brazo\nTorcido' },
        ],
      })
      res.end(JSON.stringify({ message: { role: 'assistant', content } }))
    })
    await new Promise<void>((r) => server.listen(11999, '127.0.0.1', () => r()))
    try {
      await invoke(teacher, 'settings.update', { patch: { aiProvider: 'ollama', ollamaUrl: 'http://127.0.0.1:11999', ollamaModel: 'modelo-local' } })
      await teacher.goto('/#/asistente')
      await teacher.reload()
      await teacher.getByRole('button', { name: 'Diapositivas', exact: true }).click()
      await teacher.getByTestId('ai-topic').fill('Uso del cinturón de seguridad')
      await teacher.getByTestId('ai-run').click()
      await expect(teacher.getByTestId('ai-slides')).toBeVisible()
      await teacher.getByTestId('ai-slides').scrollIntoViewIfNeeded()
      await shot(teacher, '37-asistente-diapositivas', true)
      await teacher.getByTestId('ai-create-deck').click()
      await expect(teacher.getByTestId('slides-editor')).toBeVisible()
      await expect(teacher.getByTestId('slide-thumb-3')).toBeVisible()
      await teacher.getByTestId('slide-thumb-1').click()
      await expect(teacher.getByTestId('slide-notes')).toHaveValue('Pida ejemplos a los alumnos.')
    } finally {
      server.close()
    }
  })
})
