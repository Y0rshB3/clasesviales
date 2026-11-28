// Temas de los materiales: ponerle temas a cada material, filtrar por tema,
// buscar por tema (sin importar mayúsculas ni tildes) y elegir por tema al
// armar una clase. Los materiales se crean como enlaces de prueba.
import { test, expect, type Page } from '@playwright/test'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

test.describe.serial('Temas de los materiales', () => {
  let teacher: Page

  test.beforeAll(async ({ browser }) => {
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    await openApp(teacher, '/materiales')
    await invoke(teacher, 'resources.addLink', { title: 'Tema prueba: semáforo', url: 'https://ejemplo.org/semaforo' })
    await invoke(teacher, 'resources.addLink', { title: 'Tema prueba: glorieta', url: 'https://ejemplo.org/glorieta' })
    await goTo(teacher, '/materiales', { reload: true })
  })

  test('1. Ponerle temas a un material', async () => {
    const card = teacher.getByTestId('resource-Tema prueba: semáforo')
    await card.getByTestId('card-tags-edit').click()
    const input = teacher.getByTestId('tag-input')
    await input.fill('Prioridad de paso')
    await input.press('Enter')
    await input.fill('Técnica 1, #intersecciones')
    await input.press('Enter')
    await expect(teacher.getByTestId('tag-chip')).toHaveText(['Prioridad de paso', 'Técnica 1', 'intersecciones'])
    await input.press('Backspace')
    await expect(teacher.getByTestId('tag-chip')).toHaveCount(2)
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve('docs/capturas/51-temas-de-un-material.jpg'), type: 'jpeg', quality: 82 })
    await teacher.getByTestId('tags-save').click()
    await expect(card.getByTestId('card-tags')).toContainText('Prioridad de paso')
    await expect(card.getByTestId('card-tags')).toContainText('Técnica 1')
    await expect(teacher.getByTestId('tag-filter-Prioridad de paso')).toContainText('(1)')
  })

  test('2. Reusar un tema escrito distinto y filtrar por tema', async () => {
    const card = teacher.getByTestId('resource-Tema prueba: glorieta')
    await card.getByTestId('card-tags-edit').click()
    // Se ofrece el tema que ya existe; escrito en mayúsculas y sin tilde queda igual.
    await expect(teacher.getByTestId('tag-suggestion').filter({ hasText: 'Técnica 1' })).toBeVisible()
    await teacher.getByTestId('tag-input').fill('TECNICA 1')
    await teacher.getByTestId('tag-input').press('Enter')
    await expect(teacher.getByTestId('tag-chip')).toHaveText(['Técnica 1'])
    await teacher.getByTestId('tags-save').click()
    await expect(teacher.getByTestId('tag-filter-Técnica 1')).toContainText('(2)')

    await teacher.getByTestId('tag-filter-Técnica 1').click()
    const cards = teacher.locator('[data-testid^="resource-Tema prueba"]')
    await expect(cards).toHaveCount(2)
    await teacher.getByTestId('tag-filter-Prioridad de paso').click()
    await expect(cards).toHaveCount(1)
    await expect(cards.first()).toContainText('semáforo')
    await expect(teacher.getByText('Lo que agregue ahora quedará en el tema «Prioridad de paso».')).toBeVisible()
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve('docs/capturas/52-materiales-por-tema.jpg'), type: 'jpeg', quality: 82 })
  })

  test('3. Con un tema elegido, lo nuevo queda en ese tema', async () => {
    await teacher.getByRole('button', { name: 'Agregar enlace' }).click()
    await teacher.getByTestId('link-url').fill('https://ejemplo.org/paso-peatonal')
    await teacher.getByPlaceholder('Ej.: Video sobre glorietas').fill('Tema prueba: paso peatonal')
    await teacher.getByRole('button', { name: 'Agregar', exact: true }).click()
    await expect(teacher.getByText('Quedó en el tema «Prioridad de paso».').last()).toBeVisible()
    await expect(teacher.locator('[data-testid^="resource-Tema prueba"]')).toHaveCount(2)
    await expect(teacher.getByTestId('tag-filter-Prioridad de paso')).toContainText('(2)')
    // Al tocar el tema de una tarjeta se filtra por ese tema.
    await teacher.getByRole('button', { name: 'Todos los temas' }).click()
    await teacher.getByTestId('resource-Tema prueba: glorieta').getByTitle('Ver el tema «Técnica 1»').click()
    await expect(teacher.getByTestId('tag-filter-Técnica 1')).toHaveAttribute('aria-pressed', 'true')
    await teacher.getByRole('button', { name: 'Todos los temas' }).click()
  })

  test('4. Buscar por tema, sin tildes', async () => {
    await teacher.getByLabel('Buscar materiales').fill('tecnica')
    await expect(teacher.locator('[data-testid^="resource-Tema prueba"]')).toHaveCount(2)
    await teacher.getByLabel('Buscar materiales').fill('')
  })

  test('5. Al armar la clase, elegir materiales por tema', async () => {
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase de temas', templateId: 'builtin:empty' })
    await goTo(teacher, `/clases/${cls.id}`)
    await teacher.getByTestId('add-material').first().click()
    const picker = teacher.getByTestId('picker-tags')
    await picker.getByRole('button', { name: 'Prioridad de paso' }).click()
    const rows = teacher.locator('.modal .list-item')
    await expect(rows).toHaveCount(2)
    await expect(rows.first()).toContainText('Prioridad de paso')
    await picker.getByRole('button', { name: 'Todos los temas' }).click()
    await expect(rows).not.toHaveCount(2)
  })

  test('6. Quitar todos los temas', async () => {
    await goTo(teacher, '/materiales')
    const card = teacher.getByTestId('resource-Tema prueba: paso peatonal')
    await card.getByTestId('card-tags-edit').click()
    await teacher.getByTestId('tag-chip').getByRole('button').click()
    await teacher.getByTestId('tags-save').click()
    await expect(card.getByTestId('card-tags')).toHaveCount(0)
    await expect(teacher.getByTestId('tag-filter-Prioridad de paso')).toContainText('(1)')
  })
})
