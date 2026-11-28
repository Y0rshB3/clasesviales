// «Probar con mi celular» en una pantalla de portátil (1280×720, como Windows con
// la escala de pantalla aumentada): el QR no se sale de su recuadro ni tapa el texto.
import { test, expect, type Page } from '@playwright/test'
import { resolve } from 'node:path'

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

for (const viewport of [
  { width: 1280, height: 720 },
  { width: 1024, height: 640 },
]) {
  test(`Probar con mi celular se ve bien en ${viewport.width}×${viewport.height}`, async ({ browser }) => {
    const page = await (await browser.newContext({ viewport, deviceScaleFactor: 2 })).newPage()
    await page.goto('/')
    await invoke(page, 'settings.update', { patch: { firstRunDone: true } })
    await page.goto('/#/ajustes')
    await page.reload()
    await page.getByTestId('test-phone').click()
    const qr = page.getByTestId('test-qr')
    await expect(qr.locator('svg')).toBeVisible()
    const box = (await qr.boundingBox())!
    const svg = (await qr.locator('svg').boundingBox())!
    const steps = (await page.getByTestId('test-steps').boundingBox())!
    // El QR queda dentro de su recuadro…
    expect(svg.x).toBeGreaterThanOrEqual(box.x - 1)
    expect(svg.y).toBeGreaterThanOrEqual(box.y - 1)
    expect(svg.x + svg.width).toBeLessThanOrEqual(box.x + box.width + 1)
    expect(svg.y + svg.height).toBeLessThanOrEqual(box.y + box.height + 1)
    // …no tapa las instrucciones…
    expect(steps.x).toBeGreaterThanOrEqual(box.x + box.width)
    // …y la ventana no necesita barra de desplazamiento.
    const scrolls = await page.locator('.modal-body').evaluate((el) => el.scrollHeight > el.clientHeight + 1)
    expect(scrolls).toBe(false)
    if (viewport.width === 1280) {
      await page.waitForTimeout(300)
      await page.screenshot({ path: resolve('docs/capturas/46-probar-celular.jpg'), type: 'jpeg', quality: 82 })
    }
    await page.getByRole('button', { name: 'Terminar prueba' }).click()
    await page.close()
  })
}

test('Asistente IA: pasos para conseguir la clave de Gemini y para instalar Ollama', async ({ browser }) => {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 2 })).newPage()
  await page.goto('/')
  await invoke(page, 'settings.update', { patch: { firstRunDone: true, aiProvider: 'none' } })
  await page.goto('/#/ajustes')
  await page.reload()
  const opened = () => page.evaluate(() => (window as unknown as { __AULA_TEST__?: { opened?: string[] } }).__AULA_TEST__?.opened ?? [])

  await page.getByRole('button', { name: 'En línea (Gemini)' }).click()
  const help = page.getByTestId('gemini-help')
  await expect(help).toContainText('Cómo conseguir su clave gratis')
  await expect(help).toContainText('Crear clave de API')
  await page.getByTestId('gemini-open').click()
  expect((await opened()).at(-1)).toBe('https://aistudio.google.com/app/apikey')
  await expect(page.getByText('Siga los pasos de «Cómo conseguir su clave gratis»')).toBeVisible()
  await help.scrollIntoViewIfNeeded()
  await page.waitForTimeout(300)
  await page.screenshot({ path: resolve('docs/capturas/47-clave-gemini.jpg'), type: 'jpeg', quality: 82 })

  await page.getByRole('button', { name: 'Local (Ollama)' }).click()
  await expect(page.getByTestId('ollama-help')).toContainText('ollama pull')
  await page.getByTestId('ollama-open').click()
  expect((await opened()).at(-1)).toBe('https://ollama.com/download')

  await page.getByRole('button', { name: 'Sin IA' }).click()
  await page.close()
})
