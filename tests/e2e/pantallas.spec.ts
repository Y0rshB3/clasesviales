// Pantallas en Ajustes: ponerles nombre, probar el proyector y que todo se
// actualice solo al arrastrar Mi pantalla a otra pantalla (sin cambiar de menú).
import { test, expect, type Page } from '@playwright/test'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

const SHOTS = resolve('docs/capturas')

const screen = (id: string, name: string, x: number, main: boolean) => ({
  id,
  name,
  width: 1920,
  height: 1080,
  x,
  y: 0,
  scale: 1,
  primary: id === 'portatil',
  isMainWindow: main,
  nickname: '',
})
const NORMAL = [screen('portatil', 'Pantalla 1 · 1920×1080 (portátil)', 0, true), screen('proyector', 'Pantalla 2 · 1920×1080 (proyector)', 1920, false)]
const DRAGGED = [screen('portatil', 'Pantalla 1 · 1920×1080 (portátil)', 0, false), screen('proyector', 'Pantalla 2 · 1920×1080 (proyector)', 1920, true)]

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

/** Simula lo que ve Windows: por ejemplo, que el profesor arrastró Mi pantalla a la otra. */
async function setScreens(page: Page, list: object[]) {
  await page.evaluate(async (l) => {
    await fetch('/test/monitors', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(l) })
  }, list)
}

async function audienceOpenOn(page: Page): Promise<string | null> {
  return page.evaluate(async () => (await (await fetch('/test/state')).json()).audienceOpenOn)
}

async function shot(page: Page, name: string) {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 15_000 })
  await page.waitForTimeout(400)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

test.describe.serial('Pantallas: nombres y cambios al arrastrar Mi pantalla', () => {
  let teacher: Page
  let audience: Page

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    audience = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage()
    await openApp(teacher, '/ajustes')
    await setScreens(teacher, NORMAL)
    await invoke(teacher, 'projection.close')
  })

  test.afterAll(async () => {
    await invoke(teacher, 'projection.close')
    await setScreens(teacher, NORMAL)
    await invoke(teacher, 'projection.rename', { monitorId: 'proyector', name: '' })
    await invoke(teacher, 'projection.rename', { monitorId: 'portatil', name: '' })
  })

  test('1. Cada pantalla dice si es Mi pantalla o dónde se proyectará', async () => {
    const laptop = teacher.getByTestId('monitor-portatil')
    const projector = teacher.getByTestId('monitor-proyector')
    await expect(laptop.getByTestId('badge-main')).toBeVisible()
    await expect(laptop.getByTestId('monitor-test')).toHaveCount(0)
    await expect(projector.getByTestId('badge-projector')).toHaveText('Aquí se proyectará')
  })

  test('2. Ponerles nombre para saber cuál es cuál', async () => {
    await teacher.getByTestId('monitor-proyector').getByTestId('monitor-rename').click()
    await teacher.getByTestId('monitor-name').fill('  Proyector   del aula ')
    await teacher.getByTestId('monitor-name-save').click()
    await expect(teacher.getByTestId('monitor-proyector')).toContainText('Proyector del aula')
    await teacher.getByTestId('monitor-portatil').getByTestId('monitor-rename').click()
    await teacher.getByRole('button', { name: 'Mi portátil' }).click()
    await teacher.getByTestId('monitor-name-save').click()
    await expect(teacher.getByTestId('monitor-portatil')).toContainText('Mi portátil')
    await teacher.getByTestId('monitor-proyector').getByTestId('monitor-rename').click()
    await shot(teacher, '57-nombre-de-pantalla')
    await teacher.getByRole('button', { name: 'Cancelar' }).click()
  })

  test('3. «Probar aquí» muestra el nombre de la pantalla en grande', async () => {
    await audience.goto('/audience.html')
    await teacher.getByTestId('monitor-proyector').getByTestId('monitor-test').click()
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toContainText('Pantalla de alumnos')
    await expect(stage).toContainText('Proyector del aula')
    await expect(teacher.getByTestId('monitor-proyector').getByTestId('badge-projector')).toHaveText('Aquí se ve la pantalla de alumnos')
    expect(await audienceOpenOn(teacher)).toBe('proyector')
  })

  test('4. Arrastrar Mi pantalla a la otra: Ajustes se actualiza y la pantalla de alumnos se cambia sola', async () => {
    await setScreens(teacher, DRAGGED)
    // Sin salir de Ajustes ni recargar.
    const laptop = teacher.getByTestId('monitor-portatil')
    const projector = teacher.getByTestId('monitor-proyector')
    await expect(projector.getByTestId('badge-main')).toBeVisible()
    await expect(laptop.getByTestId('badge-main')).toHaveCount(0)
    await expect(laptop.getByTestId('badge-projector')).toHaveText('Aquí se ve la pantalla de alumnos')
    await expect(laptop.getByTestId('monitor-test')).toBeVisible()
    await expect(projector.getByTestId('monitor-test')).toHaveCount(0)
    expect(await audienceOpenOn(teacher)).toBe('portatil')
    await expect(audience.getByTestId('audience-stage')).toContainText('Mi portátil')
    await shot(teacher, '58-pantallas-al-arrastrar')

    // Al volver, se puede probar de nuevo en el proyector.
    await setScreens(teacher, NORMAL)
    await expect(teacher.getByTestId('monitor-portatil').getByTestId('badge-main')).toBeVisible()
    await teacher.getByTestId('monitor-proyector').getByTestId('monitor-test').click()
    await expect.poll(() => audienceOpenOn(teacher)).toBe('proyector')
  })

  test('5. Al empezar una clase se ven los nombres', async () => {
    await invoke(teacher, 'projection.close')
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase de pantallas', templateId: 'builtin:empty' })
    await goTo(teacher, `/clases/${cls.id}`)
    await teacher.getByTestId('editor-start').click()
    const option = teacher.locator('label').filter({ hasText: 'Proyector del aula' })
    await expect(option).toContainText('Proyector del aula (Pantalla 2 · 1920×1080 (proyector))')
    await expect(option.locator('input')).toBeChecked()
    await teacher.keyboard.press('Escape')
    await expect(option).toHaveCount(0)
  })

  test('6. Las ventanas se cierran con la X o con Esc, de a una', async () => {
    await teacher.getByTestId('add-question').first().click()
    const picker = teacher.getByRole('dialog', { name: /Agregar a/ })
    await expect(picker).toBeVisible()
    await picker.getByRole('button', { name: 'Crear pregunta' }).click()
    const editor = teacher.getByRole('dialog', { name: 'Nueva pregunta' })
    await expect(editor).toBeVisible()
    await expect(teacher.getByRole('dialog')).toHaveCount(2)
    await teacher.keyboard.press('Escape')
    await expect(teacher.getByRole('dialog')).toHaveCount(1)
    await expect(picker).toBeVisible()
    await expect(editor).toHaveCount(0)
    await picker.getByTestId('modal-close').click()
    await expect(teacher.getByRole('dialog')).toHaveCount(0)
  })
})
