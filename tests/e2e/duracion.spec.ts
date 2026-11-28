// Duración de la clase: además de 1 h, 1 h 30 min y 2 h, cualquier otra en horas y minutos.
import { test, expect, type Page } from '@playwright/test'
import { goTo } from './fixtures'
import { resolve } from 'node:path'

const SHOTS = resolve('docs/capturas')

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

test.describe.serial('Duración de la clase', () => {
  let teacher: Page

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    await teacher.goto('/')
  })

  test('1. Bienvenida: primera clase de 1 h 45 min', async () => {
    await invoke(teacher, 'settings.update', { patch: { firstRunDone: false } })
    await goTo(teacher, '/bienvenida', { reload: true })
    await expect(teacher.getByTestId('welcome')).toBeVisible()
    await teacher.getByTestId('welcome-next').click()
    await teacher.getByTestId('welcome-class').fill('Clase larga')
    await teacher.getByTestId('duration-other').click()
    await teacher.getByTestId('duration-hours').selectOption('1')
    await teacher.getByTestId('duration-minutes').selectOption('45')
    await expect(teacher.getByText('= 1 h 45 min')).toBeVisible()
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve(SHOTS, '42-duracion-otra.jpg'), type: 'jpeg', quality: 82 })
    await teacher.getByTestId('welcome-next').click()
    await teacher.getByTestId('welcome-finish').click()
    await expect(teacher.getByTestId('class-editor')).toBeVisible()
    // Plantilla de 90 min ajustada: 7 partes que suman 1 h 45 min.
    await expect(teacher.getByTestId('timebar')).toContainText('Total planificado: 1 h 45 min de 1 h 45 min')
    await expect(teacher.locator('[data-testid^="block-"]')).toHaveCount(7)
  })

  test('2. Nueva clase de 45 minutos', async () => {
    await goTo(teacher, '/clases')
    await teacher.getByRole('button', { name: 'Nueva clase' }).first().click()
    await teacher.getByTestId('class-title').fill('Clase corta')
    await teacher.getByTestId('template-builtin:60').click()
    await teacher.getByTestId('duration-other').click()
    await teacher.getByTestId('duration-hours').selectOption('0')
    await teacher.getByTestId('duration-minutes').selectOption('45')
    await expect(teacher.getByText('Los minutos de cada parte se ajustarán a 45 min.')).toBeVisible()
    await teacher.getByTestId('create-class').click()
    await expect(teacher.getByTestId('class-editor')).toBeVisible()
    await expect(teacher.getByTestId('timebar')).toContainText('Total planificado: 45 min de 45 min')
  })

  test('3. Cambiar la duración en el editor', async () => {
    await expect(teacher.getByTestId('duration-other')).toHaveAttribute('aria-pressed', 'true')
    await teacher.getByTestId('duration-120').click()
    await expect(teacher.getByTestId('timebar')).toContainText('de 2 h')
    await teacher.getByTestId('duration-other').click()
    await teacher.getByTestId('duration-hours').selectOption('2')
    await teacher.getByTestId('duration-minutes').selectOption('15')
    await expect(teacher.getByTestId('timebar')).toContainText('Total planificado: 45 min de 2 h 15 min')
    // Queda guardado.
    await teacher.reload()
    await expect(teacher.getByTestId('timebar')).toContainText('de 2 h 15 min')
    await expect(teacher.getByTestId('duration-hours')).toHaveValue('2')
    await expect(teacher.getByTestId('duration-minutes')).toHaveValue('15')
  })
})
