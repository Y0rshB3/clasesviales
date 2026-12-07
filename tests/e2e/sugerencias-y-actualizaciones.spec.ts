// Ayuda: el buzón de sugerencias del profesor y el actualizador (versión nueva simulada
// por el puente de pruebas: aviso, qué trae, avance, copia de seguridad y novedades).
import { test, expect, type Page } from '@playwright/test'
import { existsSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

/** Copias automáticas en la carpeta de datos del puente de pruebas. */
const autoBackups = () => {
  const dir = resolve('tmp-e2e/datos/copias-automaticas')
  return existsSync(dir) ? readdirSync(dir).filter((f) => f.startsWith('auto-')).length : 0
}

const SHOTS = resolve('docs/capturas')
const NOTES = '• Normativa: el manual oficial como guía de estudio.\n• Ayuda: buzón de sugerencias.\n• Arreglos menores.'

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

async function setUpdate(page: Page, info: { version: string; notes?: string } | null) {
  await page.evaluate(async (i) => {
    await fetch('/test/update', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(i) })
  }, info)
}

async function bridgeState(page: Page): Promise<{ updateInstalled: string | null }> {
  return page.evaluate(async () => (await fetch('/test/state')).json())
}

async function shot(page: Page, name: string) {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 15_000 })
  await page.waitForTimeout(400)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

test.describe.serial('Ayuda: sugerencias y versiones nuevas', () => {
  let teacher: Page

  test.beforeAll(async ({ browser }) => {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, permissions: ['clipboard-read', 'clipboard-write'] })
    teacher = await ctx.newPage()
    await openApp(teacher, '/')
    await setUpdate(teacher, null)
  })

  test.afterAll(async () => {
    await setUpdate(teacher, null)
  })

  test('1. Escribir sugerencias, copiarlas y marcarlas como enviadas', async () => {
    await teacher.getByTestId('nav-suggestions').click()
    await expect(teacher.getByTestId('nav-suggestions')).toHaveClass(/router-link-active/)
    const card = teacher.getByTestId('help-suggestions')
    await expect(card).toBeVisible()
    // Sin texto no se guarda.
    await card.getByTestId('suggestion-save').click()
    await expect(teacher.getByText('Escriba su sugerencia o lo que pasó.')).toBeVisible()
    await card.getByTestId('suggestion-kind-problem').click()
    await card.getByTestId('suggestion-text').fill('Al proyectar el video de glorietas no se escuchó el sonido.')
    await card.getByTestId('suggestion-save').click()
    // Lo que se escribe mientras se guarda la anterior no se borra.
    await card.getByTestId('suggestion-kind-idea').click()
    await card.getByTestId('suggestion-text').fill('Poder imprimir las preguntas como examen.')
    const items = card.getByTestId('suggestion-item')
    await expect(items).toHaveCount(1)
    await expect(card.getByTestId('suggestion-text')).toHaveValue('Poder imprimir las preguntas como examen.')
    await card.getByTestId('suggestion-save').click()
    await expect(items).toHaveCount(2)
    await expect(card.getByTestId('suggestion-text')).toHaveValue('')
    await expect(items.first()).toContainText('Una idea')
    await expect(items.last()).toContainText('Algo no funciona')
    await expect(card.getByTestId('suggestion-unsent')).toHaveCount(2)
    // Esta copia no trae WhatsApp ni correo configurados: se copia el texto.
    await expect(card.getByTestId('suggestion-whatsapp')).toHaveCount(0)
    await shot(teacher, '68-sugerencias')
    await card.getByTestId('suggestion-copy').click()
    await expect(teacher.getByText('Copiado. Péguelo en WhatsApp')).toBeVisible()
    const copied = await teacher.evaluate(() => navigator.clipboard.readText())
    expect(copied).toMatch(/^Sugerencias para Aula Digital \(versión \d+\.\d+\.\d+\)/)
    expect(copied).toContain('Una idea (')
    expect(copied).toContain('Algo no funciona (')
    expect(copied).toContain('no se escuchó el sonido')
    await card.getByTestId('suggestion-mark-sent').click()
    await expect(card.getByTestId('suggestion-sent')).toHaveCount(2)
    await expect(card.getByTestId('suggestion-send')).toHaveCount(0)
    // Se pueden borrar.
    await items.first().getByTestId('suggestion-delete').click()
    await expect(items).toHaveCount(1)
  })

  test('2. Buscar actualizaciones: al día, sin Internet y con una versión nueva', async () => {
    await goTo(teacher, '/ayuda')
    const card = teacher.getByTestId('help-updates')
    await expect(card.getByTestId('app-version')).toHaveText(/Versión \d+\.\d+\.\d+/)
    await card.getByTestId('update-check').click()
    await expect(card.getByTestId('update-up-to-date')).toBeVisible()
    await setUpdate(teacher, { version: 'sin-internet' })
    await card.getByTestId('update-check').click()
    await expect(teacher.getByText('No se pudo buscar versiones nuevas')).toBeVisible()
    await setUpdate(teacher, { version: '9.1.0', notes: NOTES })
    await card.getByTestId('update-check').click()
    await expect(card.getByTestId('update-found')).toContainText('9.1.0')
    // El aviso de arriba aparece en todas las pantallas.
    await expect(teacher.getByTestId('update-banner')).toContainText('Hay una versión nueva de Aula Digital (9.1.0)')
  })

  test('3. Al abrir la aplicación avisa; durante una clase no se puede actualizar', async () => {
    await teacher.reload()
    await expect(teacher.getByTestId('update-banner')).toBeVisible({ timeout: 20_000 })
    await shot(teacher, '69-aviso-version-nueva')
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase de prueba del actualizador', templateId: 'builtin:empty' })
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    // En clase el aviso se esconde, y la ventana no deja actualizar.
    await expect(teacher.getByTestId('update-banner')).toHaveCount(0)
    await goTo(teacher, '/ayuda')
    await teacher.getByTestId('update-open-help').click()
    await expect(teacher.getByTestId('update-in-class')).toBeVisible()
    await expect(teacher.getByTestId('update-install')).toBeDisabled()
    await teacher.getByTestId('update-later').click()
    await invoke(teacher, 'classroom.end')
  })

  test('4. Ver qué trae y actualizar: copia de seguridad y avance', async () => {
    await expect(teacher.getByTestId('update-banner')).toBeVisible()
    await teacher.getByTestId('update-open').click()
    const dialog = teacher.getByTestId('update-dialog')
    await expect(dialog.getByTestId('update-new-version')).toHaveText('9.1.0')
    await expect(dialog.getByTestId('update-notes')).toContainText('el manual oficial como guía de estudio')
    await expect(dialog).toContainText('copia de seguridad')
    await shot(teacher, '70-version-nueva')
    const backupsBefore = autoBackups()
    await teacher.getByTestId('update-install').click()
    await expect(teacher.getByTestId('update-progress-text')).toContainText('Descargando…')
    await expect(teacher.getByTestId('update-progress-text')).toContainText('Instalando…', { timeout: 15_000 })
    await expect.poll(async () => (await bridgeState(teacher)).updateInstalled).toBe('9.1.0')
    // Mientras se instala, la ventana no se puede cerrar.
    await expect(teacher.getByTestId('update-dialog').locator('..').getByTestId('modal-close')).toHaveCount(0)
    // Antes de instalar se guardó una copia de seguridad.
    expect(autoBackups()).toBe(backupsBefore + 1)
    // Lo que se muestra después de actualizar quedó guardado.
    const s = (await invoke(teacher, 'settings.get')) as { whatsNewVersion: string; whatsNew: string }
    expect(s.whatsNewVersion).toBe('9.1.0')
    expect(s.whatsNew).toBe(NOTES)
  })

  test('5. Después de actualizar: «Novedades» una sola vez', async () => {
    await setUpdate(teacher, null)
    const version = ((await invoke(teacher, 'update.version')) as { currentVersion: string }).currentVersion
    // Simula que la aplicación ya abrió con la versión nueva.
    await invoke(teacher, 'settings.update', { patch: { whatsNewVersion: version, whatsNew: NOTES } })
    await teacher.reload()
    const news = teacher.getByTestId('whats-new')
    await expect(news).toBeVisible()
    await expect(news).toContainText('Arreglos menores')
    await expect(teacher.getByRole('dialog')).toContainText(`se actualizó a la versión ${version}`)
    await shot(teacher, '71-novedades-despues-de-actualizar')
    await teacher.getByTestId('whats-new-ok').click()
    await expect(news).toHaveCount(0)
    await teacher.reload()
    await expect(teacher.getByTestId('help')).toBeVisible()
    await teacher.waitForTimeout(500)
    await expect(teacher.getByTestId('whats-new')).toHaveCount(0)
  })

  test('6. Sin el aviso automático, no se busca al abrir', async () => {
    await setUpdate(teacher, { version: '9.2.0', notes: 'Otra versión.' })
    await goTo(teacher, '/ayuda')
    await teacher.getByTestId('update-auto').uncheck()
    await expect.poll(async () => ((await invoke(teacher, 'settings.get')) as { checkUpdates: boolean }).checkUpdates).toBe(false)
    await teacher.reload()
    await expect(teacher.getByTestId('help')).toBeVisible()
    await teacher.waitForTimeout(8000)
    await expect(teacher.getByTestId('update-banner')).toHaveCount(0)
    await teacher.getByTestId('update-auto').check()
  })
})
