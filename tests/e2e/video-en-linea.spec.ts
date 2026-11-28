// Enlaces de video: se ven dentro de la aplicación (en el proyector) y se controlan
// desde Mi pantalla. Un archivo de video servido por HTTP se reproduce de verdad;
// YouTube se incrusta con su reproductor (aquí no hay Internet para reproducirlo).
import { test, expect, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { goTo, openApp } from './fixtures'

const VIDEO = readFileSync(resolve('crates/aula-core/demo/video-pare.webm'))
const SITE = 'http://127.0.0.1:11994'
const YOUTUBE = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ'

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

test.describe.serial('Videos en línea dentro de la aplicación', () => {
  let teacher: Page
  let audience: Page
  let site: Server

  test.beforeAll(async ({ browser }) => {
    site = createServer((req, res) => {
      if (req.url !== '/clase.webm') {
        res.statusCode = 404
        return res.end()
      }
      res.setHeader('Content-Type', 'video/webm')
      res.setHeader('Accept-Ranges', 'bytes')
      const m = /bytes=(\d+)-(\d*)/.exec(req.headers.range ?? '')
      if (m) {
        const start = Number(m[1])
        const end = m[2] ? Number(m[2]) : VIDEO.length - 1
        res.statusCode = 206
        res.setHeader('Content-Range', `bytes ${start}-${end}/${VIDEO.length}`)
        return res.end(VIDEO.subarray(start, end + 1))
      }
      res.end(VIDEO)
    })
    await new Promise<void>((r) => site.listen(11994, '127.0.0.1', () => r()))
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    audience = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await openApp(teacher, '/materiales')
  })

  test.afterAll(() => site.close())

  test('1. Al agregar el enlace, avisa que el video se verá en la app', async () => {
    await teacher.getByRole('button', { name: 'Agregar enlace' }).click()
    await teacher.getByTestId('link-url').fill(YOUTUBE)
    await expect(teacher.getByTestId('link-is-video')).toContainText('Video de YouTube: se verá dentro de la aplicación')
    await teacher.getByPlaceholder('Ej.: Video sobre glorietas').fill('Video de YouTube de prueba')
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve('docs/capturas/50-enlace-video.jpg'), type: 'jpeg', quality: 82 })
    await teacher.getByRole('button', { name: 'Agregar', exact: true }).click()
    await expect(teacher.getByTestId('library')).toContainText('Video de YouTube · se ve en la app')
  })

  test('2. En clase: el video se reproduce en el proyector y se controla desde Mi pantalla', async () => {
    const file = await invoke(teacher, 'resources.addLink', { title: 'Video en línea (archivo)', url: `${SITE}/clase.webm` })
    const yt = ((await invoke(teacher, 'resources.list', {})) as { id: string; title: string }[]).find((r) => r.title === 'Video de YouTube de prueba')!
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase con videos en línea', templateId: 'builtin:empty' })
    for (const id of [file.id, yt.id]) await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'resource', refId: id })
    await goTo(teacher, `/clases/${cls.id}`)
    await expect(teacher.getByTestId('item-0').first()).toContainText('se ve dentro de la app')
    await audience.goto('/audience.html')
    await teacher.getByTestId('editor-start').click()
    await teacher.getByTestId('confirm-start').click()
    await expect(teacher.getByTestId('classroom')).toBeVisible()
    await teacher.getByTestId('show-first').click()

    // Archivo de video en Internet: el reproductor propio.
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'online_video')
    await expect(audience.locator('video')).toHaveAttribute('src', `${SITE}/clase.webm`)
    await teacher.getByTestId('video-toggle').click()
    await expect
      .poll(() => audience.locator('video').evaluate((v: HTMLVideoElement) => v.currentTime), { timeout: 15_000 })
      .toBeGreaterThan(1)
    await teacher.getByTestId('video-toggle').click()
    await expect.poll(() => audience.locator('video').evaluate((v: HTMLVideoElement) => v.paused)).toBe(true)

    // YouTube: su reproductor sin cookies, incrustado en el proyector.
    await teacher.keyboard.press('ArrowRight')
    const frame = audience.locator('iframe')
    await expect(frame).toHaveAttribute('src', /^https:\/\/www\.youtube-nocookie\.com\/embed\/dQw4w9WgXcQ\?enablejsapi=1/)
    await expect(frame).toHaveAttribute('allow', /autoplay/)
    // Mi pantalla no lo reproduce otra vez (el proyector está abierto).
    await expect(teacher.getByTestId('online-video-mirror')).toContainText('se reproduce en el proyector')
    await expect(teacher.locator('iframe')).toHaveCount(0)
    await expect(teacher.getByTestId('video-toggle')).toBeVisible()
    await teacher.getByTestId('video-toggle').click()
    await expect(teacher.getByTestId('online-video-mirror')).toContainText('▶')
    await teacher.getByTestId('end-class').click()
    await teacher.getByTestId('confirm-end').click()
  })

  test('3. Corregir un enlace: el nombre y también la dirección', async () => {
    const wrong = await invoke(teacher, 'resources.addLink', { title: 'Enlace equivocado', url: 'https://ejemplo.org/pagina-equivocada' })
    await goTo(teacher, '/materiales', { reload: true })
    const card = teacher.getByTestId('resource-Enlace equivocado')
    await card.getByRole('button', { name: 'Editar enlace' }).click()
    await expect(teacher.getByRole('dialog', { name: 'Editar enlace' })).toBeVisible()
    await expect(teacher.getByTestId('link-url')).toHaveValue('https://ejemplo.org/pagina-equivocada')
    await teacher.getByTestId('link-url').fill('https://youtu.be/dQw4w9WgXcQ')
    await expect(teacher.getByTestId('link-is-video')).toContainText('Video de YouTube')
    await teacher.getByTestId('link-title').fill('Video corregido')
    await teacher.waitForTimeout(300)
    await teacher.screenshot({ path: resolve('docs/capturas/53-editar-enlace.jpg'), type: 'jpeg', quality: 82 })
    await teacher.getByTestId('link-save').click()
    const fixed = teacher.getByTestId('resource-Video corregido')
    await expect(fixed).toContainText('Video de YouTube · se ve en la app')
    const saved = ((await invoke(teacher, 'resources.list', {})) as { id: string; url: string }[]).find((r) => r.id === wrong.id)!
    expect(saved.url).toBe('https://youtu.be/dQw4w9WgXcQ')

    // Una dirección inválida se explica y no se guarda nada.
    await fixed.getByRole('button', { name: 'Editar enlace' }).click()
    await teacher.getByTestId('link-url').fill('www.sin-https.org')
    await teacher.getByTestId('link-save').click()
    await expect(teacher.getByText('El enlace debe empezar por https://').last()).toBeVisible()
    await teacher.getByRole('button', { name: 'Cancelar' }).click()
    await expect(fixed).toBeVisible()

    // Los demás materiales solo cambian de nombre.
    const image = teacher.locator('[data-testid^="resource-"]').filter({ hasText: 'Imagen' }).first()
    await image.getByRole('button', { name: 'Cambiar nombre' }).click()
    await expect(teacher.getByRole('dialog', { name: 'Cambiar nombre' })).toBeVisible()
    await expect(teacher.getByTestId('link-url')).toHaveCount(0)
    await teacher.getByRole('button', { name: 'Cancelar' }).click()
  })
})
