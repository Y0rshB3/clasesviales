// Demostración: se abre con contenido de ejemplo y, al salir, se borra sin tocar
// las clases del profesor.
import { test, expect, type Page } from '@playwright/test'
import { goTo } from './fixtures'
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

const titles = async (page: Page) => ((await invoke(page, 'classes.list')) as { title: string }[]).map((c) => c.title).sort()

test.describe.serial('Demostración', () => {
  let teacher: Page
  let audience: Page
  let realClasses: string[] = []

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    audience = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await teacher.goto('/')
    // Datos de partida si esta prueba corre sola: una clase «real» del profesor.
    await invoke(teacher, 'settings.update', { patch: { firstRunDone: true } })
    if (!(await titles(teacher)).length) await invoke(teacher, 'classes.create', { title: 'Mi clase real', templateId: 'builtin:60' })
    realClasses = await titles(teacher)
    await goTo(teacher, '/', { reload: true })
    await expect(teacher.getByTestId('home')).toBeVisible()
  })

  test('1. Abrir la demostración desde el menú', async () => {
    await teacher.getByTestId('nav-demo').click()
    await expect(teacher.getByRole('dialog', { name: 'Ver la demostración' })).toBeVisible()
    await shot(teacher, '38-demostracion-abrir')
    await teacher.getByTestId('demo-start').click()
    await expect(teacher.getByTestId('demo-banner')).toBeVisible()
    await expect(teacher.getByTestId('continue-card')).toContainText('Señales de tránsito')
    await expect(teacher.getByTestId('nav-demo')).toHaveText('Salir de la demostración')
    expect(await titles(teacher)).toEqual(['Repaso: semáforo y conducción segura', 'Señales de tránsito'])
    await shot(teacher, '39-demostracion-inicio')
    // Viene con clases dictadas y resultados.
    await goTo(teacher, '/dictadas')
    await expect(teacher.getByTestId('sessions')).toBeVisible()
    await expect(teacher.getByTestId('sessions')).toContainText('Grupo de la tarde')
    await expect(teacher.getByTestId('activity-result').first()).toBeVisible()
  })

  test('2. Dictar la clase de la demostración', async () => {
    await audience.goto('/audience.html')
    await goTo(teacher, '/')
    await teacher.getByTestId('start-next').click()
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'standby')
    await teacher.getByTestId('show-first').click()
    await expect(stage).toHaveAttribute('data-stage', 'slide')
    await expect(teacher.getByTestId('slide-notes-private')).toContainText('nota privada')
    expect(await audience.locator('body').innerText()).not.toContain('nota privada')
    for (let i = 0; i < 3; i++) await teacher.keyboard.press('ArrowRight')
    await expect(stage).toContainText('PARE')
    await expect(audience.locator('img')).toBeVisible()
    await shot(audience, '40-demostracion-proyector')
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

  test('3. Salir: todo se borra y las clases del profesor siguen igual', async () => {
    await teacher.getByTestId('demo-exit').click()
    await expect(teacher.getByRole('dialog', { name: 'Salir de la demostración' })).toBeVisible()
    await shot(teacher, '41-demostracion-salir')
    await teacher.getByTestId('demo-confirm-exit').click()
    await expect(teacher.getByTestId('demo-banner')).toHaveCount(0)
    await expect(teacher.getByText('Demostración borrada')).toBeVisible()
    await expect(teacher.getByTestId('home')).toBeVisible()
    await expect(teacher.getByTestId('nav-demo')).toHaveText('Demostración')
    expect(await titles(teacher)).toEqual(realClasses)
    expect((await invoke(teacher, 'demo.status')).active).toBe(false)
    const sessions = (await invoke(teacher, 'sessions.list', {})) as { groupLabel: string }[]
    expect(sessions.some((s) => s.groupLabel === 'Grupo de la tarde')).toBe(false)
  })
})
