// Genera los archivos de prueba: presentación PDF (6 diapositivas), video y una imagen.
// Contenido genérico de ejemplo; no representa normativa real.
import { chromium, expect, type Page } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync } from 'node:fs'
import { resolve } from 'node:path'

export const FIXTURES = resolve('tmp-e2e/fixtures')
export const PDF = resolve(FIXTURES, 'Señalización vial - presentación.pdf')
export const VIDEO = resolve(FIXTURES, 'Glorietas - video.webm')
export const IMAGE = resolve(FIXTURES, 'Señal de pare.png')

const sign = {
  pare: `<svg viewBox="0 0 100 100" width="230"><polygon points="30,2 70,2 98,30 98,70 70,98 30,98 2,70 2,30" fill="#c8102e" stroke="#fff" stroke-width="4"/><text x="50" y="60" font-size="26" font-weight="800" fill="#fff" text-anchor="middle" font-family="Arial">PARE</text></svg>`,
  curva: `<svg viewBox="0 0 100 100" width="230"><rect x="15" y="15" width="70" height="70" transform="rotate(45 50 50)" fill="#f7c600" stroke="#111" stroke-width="4"/><path d="M38 68 C 38 45, 62 52, 62 32" stroke="#111" stroke-width="7" fill="none"/><polygon points="62,22 71,36 53,36" fill="#111"/></svg>`,
  noGiro: `<svg viewBox="0 0 100 100" width="230"><circle cx="50" cy="50" r="45" fill="#fff" stroke="#c8102e" stroke-width="9"/><path d="M42 75 V45 H62" stroke="#111" stroke-width="8" fill="none"/><polygon points="62,35 76,45 62,55" fill="#111"/><line x1="20" y1="80" x2="80" y2="20" stroke="#c8102e" stroke-width="9"/></svg>`,
}

function slide(title: string, body: string, n: number) {
  return `<section class="s"><header><span>Normas de tránsito · Señalización vial</span><span>${n} / 6</span></header><h1>${title}</h1>${body}<footer>Material de ejemplo para pruebas</footer></section>`
}

const html = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>
@page { size: 1280px 720px; margin: 0 }
body { margin: 0; font-family: 'Inter', 'DejaVu Sans', Arial, sans-serif; }
.s { width: 1280px; height: 720px; box-sizing: border-box; padding: 60px 80px; position: relative; page-break-after: always; background: linear-gradient(135deg, #ffffff 60%, #eef4ff); color: #0f172a; overflow: hidden }
.s header { display: flex; justify-content: space-between; color: #1d4ed8; font-weight: 700; font-size: 20px; letter-spacing: .02em }
.s h1 { font-size: 64px; margin: 40px 0 30px; color: #0b1f4d }
.s ul { font-size: 34px; line-height: 1.6; padding-left: 40px }
.s footer { position: absolute; bottom: 26px; left: 80px; font-size: 16px; color: #64748b }
.row { display: flex; gap: 70px; align-items: center }
.cover { background: linear-gradient(135deg, #1d4ed8, #0b1f4d); color: #fff }
.cover h1 { color: #fff; font-size: 92px; margin-top: 150px }
.cover p { font-size: 34px; opacity: .9 }
.cover header, .cover footer { color: #bfdbfe }
.tag { display:inline-block; background:#fbbf24; color:#111; padding:6px 18px; border-radius:30px; font-weight:800; font-size:24px }
</style></head><body>
<section class="s cover"><header><span>Aula Digital</span><span>1 / 6</span></header><h1>Señalización vial</h1><p>Módulo: Normas de tránsito · Clase 3</p><span class="tag">Curso teórico de conducción</span><footer>Material de ejemplo para pruebas</footer></section>
${slide('Tipos de señales', '<ul><li><b>Reglamentarias:</b> indican obligaciones o prohibiciones</li><li><b>Preventivas:</b> advierten un peligro adelante</li><li><b>Informativas:</b> orientan y guían</li><li><b>Transitorias:</b> obras o cambios temporales</li></ul>', 2)}
${slide('Señales reglamentarias', `<div class="row">${sign.pare}${sign.noGiro}<ul style="font-size:30px"><li>Forma circular u octagonal</li><li>Borde rojo</li><li>Se deben cumplir siempre</li></ul></div>`, 3)}
${slide('Señales preventivas', `<div class="row">${sign.curva}<ul style="font-size:30px"><li>Forma de rombo</li><li>Fondo amarillo</li><li>Reduzca la velocidad y preste atención</li></ul></div>`, 4)}
${slide('Marcas en el pavimento', '<ul><li>Línea continua: no se debe adelantar</li><li>Línea discontinua: se permite con precaución</li><li>Paso peatonal: el peatón tiene prioridad</li></ul>', 5)}
${slide('Resumen', '<ul><li>Identifique la señal por su forma y color</li><li>Las reglamentarias son obligatorias</li><li>Las preventivas anticipan riesgos</li><li>Respete siempre las marcas viales</li></ul>', 6)}
</body></html>`

export async function makeFixtures() {
  mkdirSync(FIXTURES, { recursive: true })
  if (existsSync(PDF) && existsSync(VIDEO) && existsSync(IMAGE)) return
  const browser = await chromium.launch()
  const page = await browser.newPage()
  await page.setContent(html)
  await page.pdf({ path: PDF, width: '1280px', height: '720px', printBackground: true })
  const img = await browser.newPage({ viewport: { width: 400, height: 400 } })
  await img.setContent(`<body style="margin:0;display:grid;place-items:center;height:400px;background:#fff">${sign.pare.replace('width="230"', 'width="360"')}</body>`)
  await img.screenshot({ path: IMAGE })
  await browser.close()
  // Video WebM (VP9): Chromium de pruebas no incluye H.264; WebView2 en Windows sí reproduce MP4.
  const font = '/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf'
  const banner = "drawbox=x=0:y=560:w=1280:h=160:color=0x0b1f4d@0.85:t=fill"
  const filter = existsSync(font)
    ? `${banner},drawtext=fontfile=${font}:text='Video de ejemplo · Glorietas':fontcolor=white:fontsize=48:x=60:y=620`
    : banner
  execFileSync('ffmpeg', [
    '-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=1280x720:rate=25', '-t', '8',
    '-vf', filter, '-c:v', 'libvpx-vp9', '-b:v', '800k', '-pix_fmt', 'yuv420p', VIDEO,
  ])
}

// Identificador de cada pantalla, para comprobar que se llegó a ella.
const VIEW_IDS: Record<string, string> = {
  '': 'home',
  clases: 'classes',
  materiales: 'library',
  preguntas: 'questions',
  normativa: 'legislation',
  dictadas: 'sessions',
  ajustes: 'settings',
  asistente: 'assistant',
  ayuda: 'help',
  bienvenida: 'welcome',
  diapositivas: 'slides-editor',
}

/**
 * Va a una pantalla (por ejemplo «/ajustes») y comprueba que se ve. Si la
 * navegación no llegó (porque el enrutador aún estaba ocupado), lo intenta de nuevo.
 */
export async function goTo(page: Page, path: string, opts: { reload?: boolean } = {}) {
  const parts = path.replace(/^\//, '').split(/[?#]/)[0].split('/')
  // «/clases/<id>» es el editor de una clase; el resto, la pantalla de su primera parte.
  const id = parts[0] === 'clases' && parts[1] ? 'class-editor' : VIEW_IDS[parts[0]]
  await expect(async () => {
    await page.goto(`/#${path}`)
    if (opts.reload) await page.reload()
    if (id) await expect(page.getByTestId(id)).toBeVisible({ timeout: 5000 })
  }).toPass({ timeout: 45_000 })
}

/**
 * Abre la aplicación directamente en una pantalla, con los ajustes indicados.
 * Espera a que termine de arrancar antes de cambiar de pantalla.
 */
export async function openApp(page: Page, path: string, patch: object = {}) {
  await page.goto('/')
  await page.locator('[data-testid="home"], [data-testid="welcome"]').first().waitFor()
  await page.evaluate(
    async (p) => {
      await fetch('/api/invoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cmd: 'settings.update', args: { patch: p } }) })
    },
    { firstRunDone: true, ...patch },
  )
  await goTo(page, path, { reload: true })
}
