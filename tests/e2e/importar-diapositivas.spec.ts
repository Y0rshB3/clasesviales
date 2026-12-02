// Editor de diapositivas: importar un PowerPoint o PDF (igual que el original, como
// texto editable o ordenado por la IA) y mejorar una diapositiva con la IA.
// La IA es un Ollama simulado; el PDF es el de ejemplo de las pruebas.
import { test, expect, type Page } from '@playwright/test'
import { createServer, type Server } from 'node:http'
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { PDF, goTo, openApp } from './fixtures'

const SHOTS = resolve('docs/capturas')
const PPTX = resolve('tests/fixtures/Prioridad de paso.pptx')
const DESIGN = resolve('tests/fixtures/Tarjeta con diseño.pptx')
const OUT = resolve('tmp-e2e/descargas')
const AI = 'http://127.0.0.1:11993'

async function invoke(page: Page, cmd: string, args: object = {}) {
  return page.evaluate(
    async ([c, a]) => (await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: c, args: a }) })).json(),
    [cmd, args] as const,
  )
}

async function shot(page: Page, name: string) {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 15_000 })
  await page.waitForTimeout(500)
  await page.screenshot({ path: resolve(SHOTS, `${name}.jpg`), type: 'jpeg', quality: 82 })
}

function pickFile(page: Page, path: string) {
  return page.evaluate((p) => {
    const w = window as unknown as { __AULA_TEST__?: object }
    w.__AULA_TEST__ = { ...(w.__AULA_TEST__ ?? {}), pickFiles: () => [p] }
  }, path)
}

test.describe.serial('Importar un PowerPoint o PDF al editor de diapositivas', () => {
  let teacher: Page
  let ai: Server
  const prompts: string[] = []
  let deckId = ''

  test.beforeAll(async ({ browser }) => {
    ai = createServer((req, res) => {
      res.setHeader('Content-Type', 'application/json')
      if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'modelo-local' }] }))
      let body = ''
      req.on('data', (c) => (body += c))
      req.on('end', () => {
        prompts.push(body)
        // Mejorar textos de un PowerPoint: los mismos id, con el texto «revisado».
        if (body.includes('misma cantidad de palabras')) {
          const sent = JSON.parse(JSON.parse(body).messages.at(-1).content.match(/Textos: (\[.*\])\n/)[1]) as { id: string; text: string }[]
          const texts = sent.map((t) => ({ id: t.id, text: `${t.text} (revisado)` }))
          return res.end(JSON.stringify({ message: { role: 'assistant', content: JSON.stringify({ texts }) } }))
        }
        const slides = body.includes('UNA sola diapositiva')
          ? [{ layout: 'bullets', title: 'Señales reglamentarias: se cumplen siempre', body: 'Forma circular u octagonal\nBorde rojo\nSon obligatorias', notes: 'Muestre una señal de PARE real.' }]
          : [
              { layout: 'title', title: 'Señalización vial', body: 'Clase 3 · Normas de tránsito' },
              { layout: 'bullets', title: 'Cuatro tipos de señales', body: 'Reglamentarias\nPreventivas\nInformativas\nTransitorias', notes: 'Pida un ejemplo de cada una.' },
              { layout: 'big_text', title: 'Forma y color dicen qué señal es', body: 'Resumen' },
            ]
        res.end(JSON.stringify({ message: { role: 'assistant', content: JSON.stringify({ slides }) } }))
      })
    })
    await new Promise<void>((r) => ai.listen(11993, '127.0.0.1', () => r()))
    teacher = await (await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 })).newPage()
    await openApp(teacher, '/materiales', { aiProvider: 'ollama', ollamaUrl: AI, ollamaModel: 'modelo-local' })
    deckId = (await invoke(teacher, 'slides.create', { title: 'Nueva presentación' })).id
    await goTo(teacher, `/diapositivas/${deckId}`)
  })

  test.afterAll(() => ai.close())

  test('1. Igual que el original: cada página tal cual', async () => {
    await teacher.getByTestId('slides-import').click()
    await pickFile(teacher, PDF)
    await teacher.getByTestId('import-pick-file').click()
    await expect(teacher.getByTestId('import-to')).toHaveValue('6')
    await expect(teacher.getByTestId('import-mode-page')).toHaveClass(/on/)
    await shot(teacher, '54-importar-powerpoint')
    await teacher.getByTestId('import-run').click()
    await expect(teacher.getByText('Se agregaron 6 diapositivas.')).toBeVisible()
    // La portada vacía se reemplaza y la presentación toma el nombre del archivo.
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(6)
    await expect(teacher.getByTestId('slides-title')).toHaveValue('Señalización vial presentación')
    await expect(teacher.getByTestId('page-info')).toContainText('la página 1')
    await expect(teacher.getByTestId('slide-preview').locator('canvas')).toBeVisible()
    await teacher.getByTestId('slide-notes').fill('NOTA_DE_LA_PAGINA: empezar preguntando qué señales conocen.')
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓')
    await teacher.getByTestId('slide-thumb-2').click()
    await expect(teacher.getByTestId('page-info')).toContainText('la página 3')
    await shot(teacher, '56-pagina-original')
    await teacher.getByTestId('slide-thumb-0').click()
  })

  test('2. En clase: el proyector muestra la página y no las notas', async () => {
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase con páginas importadas', templateId: 'builtin:empty' })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'resource', refId: deckId })
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 } })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage).toHaveAttribute('data-stage', 'slide')
    await expect(stage.locator('.sl-layout-page canvas')).toBeVisible()
    const state = await invoke(teacher, 'classroom.state')
    expect(JSON.stringify(state.audience)).not.toContain('NOTA_DE_LA_PAGINA')
    expect(state.session.slideNotes).toContain('NOTA_DE_LA_PAGINA')
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })

  test('3. Convertir una página en texto que se puede editar', async () => {
    await teacher.getByTestId('slide-thumb-1').click()
    await expect(teacher.getByTestId('page-info')).toContainText('la página 2')
    await teacher.getByTestId('page-to-text').click()
    // El encabezado que se repite en todas las páginas no queda como título.
    await expect(teacher.getByTestId('slide-title')).toHaveValue('Tipos de señales')
    await expect(teacher.getByTestId('slide-body')).toHaveValue(/Reglamentarias: indican obligaciones o prohibiciones/)
    await expect(teacher.getByTestId('slide-body')).not.toHaveValue(/Material de ejemplo|2 \/ 6/)
    await expect(teacher.getByTestId('slide-preview')).toContainText('Tipos de señales')
  })

  test('4. Como texto editable, varias páginas a la vez', async () => {
    await teacher.getByTestId('slide-thumb-5').click()
    await teacher.getByTestId('slides-import').click()
    await teacher.getByTestId('import-source').selectOption({ label: 'Señalización vial presentación · 6 págs.' })
    await teacher.getByTestId('import-from').fill('3')
    await teacher.getByTestId('import-to').fill('4')
    await teacher.getByTestId('import-mode-text').click()
    await teacher.getByTestId('import-run').click()
    await expect(teacher.getByText('Se agregaron 2 diapositivas.')).toBeVisible()
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(8)
    // Quedan después de la que estaba elegida, y se puede escribir en ellas.
    await expect(teacher.getByTestId('slide-title')).toHaveValue('Señales reglamentarias')
    await expect(teacher.getByTestId('slide-body')).toHaveValue(/Borde rojo/)
    await teacher.getByTestId('slide-thumb-7').click()
    await expect(teacher.getByTestId('slide-title')).toHaveValue('Señales preventivas')
  })

  test('5. Que la IA las ordene (borrador basado solo en el texto)', async () => {
    await teacher.getByTestId('slides-import').click()
    await teacher.getByTestId('import-source').selectOption({ label: 'Señalización vial presentación · 6 págs.' })
    await teacher.getByTestId('import-mode-ai').click()
    await expect(teacher.getByText('La IA de este equipo lee el texto: nada sale del computador.')).toBeVisible()
    await teacher.getByTestId('import-ai-count').selectOption('5')
    await teacher.getByTestId('import-run').click()
    await expect(teacher.getByText('Se agregaron 3 diapositivas.')).toBeVisible()
    await expect(teacher.getByText('Borrador de la IA: revise cada diapositiva')).toBeVisible()
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(11)
    const sent = prompts.at(-1)!
    expect(sent).toContain('Usa SOLO la información del material del profesor')
    expect(sent).toContain('[Página 2]')
    expect(sent).toContain('Tipos de señales')
    expect(sent).not.toContain('Material de ejemplo para pruebas')
  })

  test('6. Mejorar una diapositiva con la IA', async () => {
    await teacher.getByTestId('slide-thumb-6').click()
    await expect(teacher.getByTestId('slide-title')).toHaveValue('Señales reglamentarias')
    await teacher.getByTestId('slide-ai').click()
    const proposal = teacher.getByTestId('ai-proposal')
    await expect(proposal).toContainText('Señales reglamentarias: se cumplen siempre')
    await expect(proposal).toContainText('Muestre una señal de PARE real.')
    expect(prompts.at(-1)).toContain('Borde rojo')
    await shot(teacher, '55-mejorar-con-ia')
    await teacher.getByTestId('ai-proposal-use').click()
    await expect(teacher.getByTestId('slide-title')).toHaveValue('Señales reglamentarias: se cumplen siempre')
    await expect(teacher.getByTestId('slide-notes')).toHaveValue(/Sugerencia de la IA: Muestre una señal de PARE real\./)
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(11)
    // Una página original también se puede mejorar: la IA usa su texto.
    await teacher.getByTestId('slide-thumb-2').click()
    await expect(teacher.getByTestId('page-info')).toContainText('la página 3')
    await teacher.getByTestId('slide-ai').click()
    await expect(teacher.getByTestId('ai-proposal')).toBeVisible()
    expect(prompts.at(-1)).toContain('Forma circular u octagonal')
    await teacher.getByTestId('ai-proposal-add').click()
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(12)
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓')
  })

  test('7. Si el PDF original va a la papelera, la presentación se sigue guardando', async () => {
    const pdf = ((await invoke(teacher, 'resources.list', { kind: 'pdf', includeSources: true })) as { id: string; title: string }[]).find(
      (r) => r.title === 'Señalización vial presentación',
    )!
    await invoke(teacher, 'resources.delete', { id: pdf.id })
    await goTo(teacher, `/diapositivas/${deckId}`, { reload: true })
    await teacher.getByTestId('slide-thumb-0').click()
    await expect(teacher.getByTestId('page-missing')).toBeVisible()
    await teacher.getByTestId('slide-notes').fill('Nota escrita con el PDF en la papelera.')
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓')
    await invoke(teacher, 'trash.restore', { entity: 'resources', id: pdf.id })
    await goTo(teacher, `/diapositivas/${deckId}`, { reload: true })
    await teacher.getByTestId('slide-thumb-0').click()
    await expect(teacher.getByTestId('page-missing')).toHaveCount(0)
    await expect(teacher.getByTestId('slide-notes')).toHaveValue('Nota escrita con el PDF en la papelera.')
    await expect(teacher.getByTestId('slide-preview').locator('canvas')).toBeVisible()
  })

  test('9. PowerPoint con diseño: los textos se cambian ahí mismo, sobre el diseño', async () => {
    const status = await invoke(teacher, 'converters.status', { refresh: true })
    test.skip(!status.available?.length, 'LibreOffice no está instalado en este equipo')
    const fresh = await invoke(teacher, 'slides.create', { title: 'Nueva presentación' })
    deckId = fresh.id
    await goTo(teacher, `/diapositivas/${fresh.id}`)
    await teacher.getByTestId('slides-import').click()
    await pickFile(teacher, DESIGN)
    await teacher.getByTestId('import-pick-file').click()
    await expect(teacher.getByTestId('import-to')).toHaveValue('3', { timeout: 60_000 })
    await expect(teacher.getByTestId('import-mode-page')).toContainText('Sus textos se cambian ahí mismo')
    await expect(teacher.getByTestId('import-mode-page')).toContainText('Conserva su diseño')
    await expect(teacher.getByTestId('import-mode-text')).toContainText('Cambia el diseño')
    await expect(teacher.getByTestId('import-mode-ai_texts')).toContainText('Conserva su diseño')
    await shot(teacher, '62-importar-con-diseno')
    await teacher.getByTestId('import-run').click()
    await expect(teacher.getByText('Se agregaron 3 diapositivas.')).toBeVisible({ timeout: 60_000 })
    await expect(teacher.getByTestId('slides-title')).toHaveValue('Tarjeta con diseño')
    // En Materiales se ve una sola tarjeta: la presentación (el PowerPoint queda dentro).
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓')
    const inMaterials = ((await invoke(teacher, 'resources.list', {})) as { kind: string; title: string }[]).filter((r) => r.title === 'Tarjeta con diseño')
    expect(inMaterials.map((r) => r.kind)).toEqual(['slides'])

    // Los textos del PowerPoint están en el panel y sobre la diapositiva.
    const fields = teacher.getByTestId('page-text')
    await expect(fields).toHaveCount(3)
    await expect(fields.first()).toHaveValue('SEÑAL DE PARE')
    // Tocar el título en la diapositiva y escribir ahí mismo.
    await teacher.getByTestId('slide-text-hit').first().click()
    const active = teacher.getByTestId('slide-text-active')
    await expect(active).toBeFocused()
    await teacher.keyboard.type(' ¡ALTO!')
    await expect(fields.first()).toHaveValue('SEÑAL DE PARE ¡ALTO!')
    await expect(teacher.getByTestId('slide-preview').getByTestId('slide-erase')).toHaveCount(1)
    // También desde el panel; y «Restaurar» vuelve al original.
    await fields.nth(2).fill('Clase 4 · Señales')
    await fields.nth(1).fill('Texto que no queda')
    await teacher.getByTestId('page-text-restore').nth(1).click()
    await expect(fields.nth(1)).toHaveValue('Deténgase por completo\nantes de la línea')
    await teacher.keyboard.press('Escape')
    await expect(teacher.getByTestId('save-state')).toHaveText('Guardado ✓')
    await teacher.getByTestId('slide-text-hit').first().hover()
    await shot(teacher, '63-powerpoint-texto-editable')

    // En el proyector: el diseño original con los textos nuevos.
    const cls = await invoke(teacher, 'classes.create', { title: 'Clase con PowerPoint editado', templateId: 'builtin:empty' })
    await invoke(teacher, 'items.add', { blockId: cls.blocks[0].id, itemType: 'resource', refId: fresh.id })
    const audience = await (await teacher.context().browser()!.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 })).newPage()
    await audience.goto('/audience.html')
    await invoke(teacher, 'classroom.start', { classId: cls.id })
    await invoke(teacher, 'classroom.show')
    const stage = audience.getByTestId('audience-stage')
    await expect(stage.getByTestId('slide-text')).toHaveText(['SEÑAL DE PARE ¡ALTO!', 'Clase 4 · Señales'])
    await expect(stage.getByTestId('slide-erase')).toHaveCount(1)
    await expect(stage.getByTestId('slide-text-hit')).toHaveCount(0)
    await audience.waitForTimeout(1500)
    await audience.screenshot({ path: resolve(SHOTS, '64-alumnos-powerpoint-editado.jpg'), type: 'jpeg', quality: 82 })
    await invoke(teacher, 'classroom.end')
    await audience.close()
  })

  test('10. La IA mejora los textos sin cambiar el diseño', async () => {
    test.skip(!deckId, 'necesita la prueba anterior')
    await teacher.getByTestId('slide-thumb-1').click()
    await expect(teacher.getByTestId('page-text').first()).toHaveValue('Qué hacer en un PARE')
    await teacher.getByTestId('slide-ai').click()
    await expect(teacher.getByTestId('ai-texts-proposal')).toBeVisible()
    await expect(teacher.getByTestId('ai-texts-proposal').getByTestId('slide-text').first()).toContainText('(revisado)')
    await teacher.getByTestId('ai-texts-use').click()
    await expect(teacher.getByTestId('page-text').first()).toHaveValue('Qué hacer en un PARE (revisado)')
    await expect(teacher.getByText('El diseño no cambió')).toBeVisible()
  })

  test('11. Descargar como PowerPoint para seguir en PowerPoint o LibreOffice', async () => {
    test.skip(!deckId, 'necesita la prueba anterior')
    mkdirSync(OUT, { recursive: true })
    const file = resolve(OUT, 'Tarjeta editada.pptx')
    await teacher.evaluate((p) => {
      const w = window as unknown as { __AULA_TEST__?: object }
      w.__AULA_TEST__ = { ...(w.__AULA_TEST__ ?? {}), savePath: p }
    }, file)
    await teacher.getByTestId('slides-export').click()
    // 2 en la portada y 2 que cambió la IA en la segunda.
    await expect(teacher.getByText(/PowerPoint guardado \(4 textos cambiados\)/)).toBeVisible()
    expect(existsSync(file)).toBe(true)
    const slide1 = execFileSync('unzip', ['-p', file, 'ppt/slides/slide1.xml']).toString()
    expect(slide1).toContain('SEÑAL DE PARE ¡ALTO!')
    expect(slide1).toContain('Clase 4 · Señales')
    expect(slide1).toContain('C8102E')
    expect(execFileSync('unzip', ['-p', file, 'ppt/slides/slide2.xml']).toString()).toContain('Qué hacer en un PARE (revisado)')
  })

  test('12. Importar y que la IA mejore los textos, con el mismo diseño', async () => {
    test.skip(!deckId, 'necesita la prueba anterior')
    const fresh = await invoke(teacher, 'slides.create', { title: 'Nueva presentación' })
    await goTo(teacher, `/diapositivas/${fresh.id}`)
    await teacher.getByTestId('slides-import').click()
    await teacher.getByTestId('import-source').selectOption({ label: 'Tarjeta con diseño · 3 págs.' })
    await teacher.getByTestId('import-mode-ai_texts').click()
    await teacher.getByTestId('import-run').click()
    await expect(teacher.getByText(/La IA mejoró los textos de 3 diapositivas, sin cambiar el diseño/)).toBeVisible({ timeout: 30_000 })
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(3)
    await expect(teacher.getByTestId('page-text').first()).toHaveValue('SEÑAL DE PARE (revisado)')
    await expect(teacher.getByTestId('slide-preview').getByTestId('slide-erase')).toHaveCount(1)
  })

  test('8. Un PowerPoint real se convierte y se importa', async () => {
    const status = await invoke(teacher, 'converters.status', { refresh: true })
    test.skip(!status.available?.length, 'LibreOffice no está instalado en este equipo')
    const fresh = await invoke(teacher, 'slides.create', { title: 'Nueva presentación' })
    await goTo(teacher, `/diapositivas/${fresh.id}`)
    await teacher.getByTestId('slides-import').click()
    await pickFile(teacher, PPTX)
    await teacher.getByTestId('import-pick-file').click()
    await expect(teacher.getByTestId('import-to')).toHaveValue('4', { timeout: 60_000 })
    await expect(teacher.getByTestId('import-slides')).toContainText('de 4 diapositivas del PowerPoint')
    await teacher.getByTestId('import-run').click()
    await expect(teacher.locator('[data-testid^="slide-thumb-"]')).toHaveCount(4)
    await expect(teacher.getByTestId('slides-title')).toHaveValue('Prioridad de paso')
  })
})
