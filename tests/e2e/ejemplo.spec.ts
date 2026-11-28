// Clase de ejemplo: un botón arma una clase completa para probar la aplicación.
import { test, expect, type Page } from '@playwright/test'
import { resolve } from 'node:path'

const SHOTS = resolve('docs/capturas')

async function shot(page: Page, name: string) {
  await page.locator('.toast').first().waitFor({ state: 'detached', timeout: 10_000 }).catch(() => {})
  await page.waitForTimeout(400)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

test.describe.serial('Clase de ejemplo', () => {
  let teacher: Page
  let audience: Page

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    audience = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await teacher.goto('/')
    await invoke(teacher, 'settings.update', { patch: { firstRunDone: true } })
    await teacher.reload()
    await expect(teacher.getByTestId('home')).toBeVisible()
  })

  test('1. Abrir la clase de ejemplo desde Ayuda', async () => {
    await teacher.goto('/#/ayuda')
    await teacher.getByTestId('help-demo').getByRole('button').click()
    await expect(teacher.getByTestId('class-editor')).toBeVisible()
    await expect(teacher.getByTestId('editor-title')).toHaveValue('Clase de ejemplo: Señales de tránsito')
    await expect(teacher.locator('[data-testid^="block-"]')).toHaveCount(5)
    await expect(teacher.getByTestId('timebar')).toContainText('Total planificado: 1 h de 1 h')
    await expect(teacher.getByText('Señales de tránsito (ejemplo)').first()).toBeVisible()
    await expect(teacher.getByText('Video: detenerse en el PARE')).toBeVisible()
    await shot(teacher, '38-clase-ejemplo')
    // Pedirla otra vez abre la misma (no se duplica).
    const again = await invoke(teacher, 'demo.load')
    expect(again.created).toBe(false)
  })

  test('2. Dictarla: diapositivas, video y notas privadas', async () => {
    await audience.goto('/audience.html')
    await teacher.getByTestId('editor-start').click()
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'standby')
    await teacher.getByTestId('show-first').click()
    await expect(stage).toHaveAttribute('data-stage', 'slide')
    await expect(stage).toContainText('Señales de tránsito')
    await expect(teacher.getByTestId('slide-notes-private')).toContainText('nota privada')
    expect(await audience.locator('body').innerText()).not.toContain('nota privada')
    // Hasta la diapositiva con la imagen de la señal de PARE.
    for (let i = 0; i < 3; i++) await teacher.keyboard.press('ArrowRight')
    await expect(stage).toContainText('PARE')
    await expect(audience.locator('img')).toBeVisible()
    await shot(audience, '39-alumnos-ejemplo-pare')
    // Video (WebM incluido en la aplicación).
    await teacher.getByTestId('plan-item-2-0').click()
    await expect(stage).toHaveAttribute('data-stage', 'video')
    await teacher.getByTestId('video-toggle').click()
    await expect
      .poll(() => audience.locator('video').evaluate((v: HTMLVideoElement) => v.currentTime), { timeout: 10_000 })
      .toBeGreaterThan(1)
    await teacher.getByTestId('end-class').click()
    await teacher.getByTestId('confirm-end').click()
    await expect(teacher.getByTestId('sessions')).toBeVisible()
  })
})
