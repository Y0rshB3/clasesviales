// Genera los archivos de la «clase de ejemplo» que viene dentro de la aplicación
// (crates/aula-core/demo/). Se ejecuta a mano solo si se quiere cambiar el ejemplo:
//
//   node scripts/make-demo-assets.mjs
//
// Necesita Playwright (Chromium) y ffmpeg con libvpx-vp9. El contenido es genérico
// (formas universales de las señales y el semáforo); no reproduce normativa de ningún país.
import { chromium } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const OUT = resolve('crates/aula-core/demo')
mkdirSync(OUT, { recursive: true })

const FONT = "'Inter', 'DejaVu Sans', 'Segoe UI', Arial, sans-serif"

const pare = (w) =>
  `<svg viewBox="0 0 100 100" width="${w}" height="${w}"><polygon points="30,2 70,2 98,30 98,70 70,98 30,98 2,70 2,30" fill="#c8102e" stroke="#fff" stroke-width="4"/><text x="50" y="59" font-size="25" font-weight="800" fill="#fff" text-anchor="middle" font-family="Arial, sans-serif">PARE</text></svg>`
const ceda = (w) =>
  `<svg viewBox="0 0 100 92" width="${w}" height="${w * 0.92}"><polygon points="4,4 96,4 50,88" fill="#fff" stroke="#c8102e" stroke-width="9" stroke-linejoin="round"/><text x="50" y="33" font-size="11.5" font-weight="800" fill="#c8102e" text-anchor="middle" font-family="Arial, sans-serif">CEDA EL</text><text x="50" y="47" font-size="11.5" font-weight="800" fill="#c8102e" text-anchor="middle" font-family="Arial, sans-serif">PASO</text></svg>`
const semaforo = (w) =>
  `<svg viewBox="0 0 60 150" width="${w * 0.4}" height="${w}"><rect x="4" y="4" width="52" height="142" rx="12" fill="#1f2937"/><circle cx="30" cy="31" r="17" fill="#ef4444"/><circle cx="30" cy="75" r="17" fill="#f59e0b"/><circle cx="30" cy="119" r="17" fill="#22c55e"/></svg>`

const browser = await chromium.launch()

// ---------- Imágenes (PNG con fondo transparente) ----------
async function png(svg, file) {
  const page = await browser.newPage({ viewport: { width: 480, height: 480 } })
  await page.setContent(`<body style="margin:0;display:grid;place-items:center;height:480px;background:transparent">${svg}</body>`)
  await page.screenshot({ path: join(OUT, file), omitBackground: true })
  await page.close()
}
await png(pare(420), 'pare.png')
await png(ceda(440), 'ceda.png')

// ---------- PDF de lectura (3 páginas 16:9, se proyecta bien) ----------
const footer = '<footer>Contenido de ejemplo · Verifique siempre con la normativa vigente de su país</footer>'
const pdfHtml = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>
@page { size: 1280px 720px; margin: 0 }
body { margin: 0; font-family: ${FONT}; color: #0f172a }
.p { width: 1280px; height: 720px; box-sizing: border-box; padding: 56px 80px; position: relative; page-break-after: always; overflow: hidden; background: #fff }
.p header { display: flex; justify-content: space-between; color: #1d4ed8; font-weight: 700; font-size: 20px }
.p h1 { font-size: 58px; margin: 26px 0 30px; color: #0b1f4d }
.p footer { position: absolute; bottom: 24px; left: 80px; right: 80px; font-size: 16px; color: #64748b; border-top: 1px solid #e2e8f0; padding-top: 12px }
.cover { background: linear-gradient(135deg, #0b1f4d, #1d4ed8); color: #fff }
.cover h1 { color: #fff; font-size: 84px; margin-top: 150px; line-height: 1.05 }
.cover p { font-size: 30px; opacity: .9 }
.cover header, .cover footer { color: #bfdbfe; border-color: rgba(255,255,255,.2) }
.grid { display: grid; grid-template-columns: 1fr 1fr; gap: 40px }
.box { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 18px; background: #f1f5f9; border-radius: 22px; padding: 28px 34px }
.box svg { flex: 0 0 auto }
.box h2 { margin: 0 0 8px; font-size: 34px }
.box p { margin: 0; font-size: 25px; line-height: 1.45; color: #334155 }
.lights svg { flex: 0 0 auto }
.lights { display: flex; gap: 60px; align-items: center }
.lights ul { list-style: none; padding: 0; margin: 0; font-size: 30px; line-height: 2.1 }
.dot { display: inline-block; width: 26px; height: 26px; border-radius: 50%; margin-right: 16px; vertical-align: -3px }
</style></head><body>
<section class="p cover"><header><span>Aula Digital</span><span>1 / 3</span></header>
<h1>Señales y semáforo</h1><p>Material de lectura · Clase de ejemplo</p>${footer}</section>
<section class="p"><header><span>Forma y color</span><span>2 / 3</span></header>
<h1 style="margin-bottom: 24px">La forma también comunica</h1>
<div class="grid">
<div class="box">${pare(190)}<div><h2>PARE</h2><p>Octágono rojo. Detenerse <b>por completo</b> antes de la línea y continuar solo si es seguro.</p></div></div>
<div class="box">${ceda(200)}<div><h2>CEDA EL PASO</h2><p>Triángulo con un vértice hacia abajo. Reducir la velocidad y detenerse si viene alguien.</p></div></div>
</div>${footer}</section>
<section class="p"><header><span>El semáforo</span><span>3 / 3</span></header>
<h1>Tres luces, tres decisiones</h1>
<div class="lights">${semaforo(380)}<ul>
<li><span class="dot" style="background:#ef4444"></span><b>Rojo:</b> detenerse antes de la línea.</li>
<li><span class="dot" style="background:#f59e0b"></span><b>Amarillo:</b> prepararse para detenerse.</li>
<li><span class="dot" style="background:#22c55e"></span><b>Verde:</b> avanzar si la vía está libre.</li>
</ul></div>${footer}</section>
</body></html>`
{
  const page = await browser.newPage()
  await page.setContent(pdfHtml)
  await page.pdf({ path: join(OUT, 'lectura.pdf'), width: '1280px', height: '720px', printBackground: true })
  await page.close()
}

// ---------- Video: un auto se detiene en el PARE (vista desde arriba, 12 s) ----------
// Se dibuja con HTML y CSS, se capturan los cuadros y ffmpeg los une en WebM (VP9),
// que se reproduce tanto en Windows (WebView2) como en Chromium.
const SECONDS = 12
const FPS = 25
const carSvg = (color) =>
  `<svg viewBox="0 0 60 110" width="60" height="110"><rect x="2" y="2" width="56" height="106" rx="16" fill="${color}"/><rect x="9" y="22" width="42" height="22" rx="6" fill="#bfdbfe"/><rect x="9" y="72" width="42" height="16" rx="5" fill="#bfdbfe"/><rect x="6" y="3" width="12" height="6" rx="2" fill="#fde68a"/><rect x="42" y="3" width="12" height="6" rx="2" fill="#fde68a"/></svg>`
const videoHtml = `<!doctype html><html lang="es"><head><meta charset="utf-8"><style>
body { margin: 0; width: 1280px; height: 720px; overflow: hidden; background: #6fae5f; font-family: ${FONT} }
.road-h { position: absolute; left: 0; right: 0; top: 230px; height: 200px; background: #4b5563 }
.road-v { position: absolute; top: 0; bottom: 0; left: 540px; width: 200px; background: #4b5563 }
.dash-h { position: absolute; left: 0; right: 0; top: 327px; height: 6px; background: repeating-linear-gradient(90deg, #f8fafc 0 40px, transparent 40px 80px) }
.dash-v { position: absolute; top: 430px; bottom: 0; left: 637px; width: 6px; background: repeating-linear-gradient(180deg, #f8fafc 0 40px, transparent 40px 80px) }
.dash-v2 { position: absolute; top: 0; height: 230px; left: 637px; width: 6px; background: repeating-linear-gradient(180deg, #f8fafc 0 40px, transparent 40px 80px) }
.stop-line { position: absolute; left: 643px; width: 97px; top: 438px; height: 12px; background: #fff }
.sign { position: absolute; left: 758px; top: 448px; filter: drop-shadow(0 3px 4px rgba(0,0,0,.35)) }
.post { position: absolute; left: 794px; top: 520px; width: 8px; height: 60px; background: #94a3b8 }
.car { position: absolute; left: 660px; top: 740px; animation: me ${SECONDS}s linear forwards }
.cross { position: absolute; top: 352px; left: -160px; transform: rotate(90deg); animation: cross ${SECONDS}s linear forwards }
@keyframes me {
  0% { top: 740px; animation-timing-function: cubic-bezier(.2,.6,.35,1) }
  29% { top: 456px }
  79% { top: 456px; animation-timing-function: cubic-bezier(.55,0,.8,.4) }
  100% { top: -160px }
}
@keyframes cross {
  0%, 40% { left: -160px }
  70%, 100% { left: 1440px }
}
.look { position: absolute; top: 470px; font-size: 54px; font-weight: 900; color: #fde047; opacity: 0; text-shadow: 0 2px 6px rgba(0,0,0,.6) }
.look.l { left: 590px; animation: lookL ${SECONDS}s linear forwards }
.look.r { left: 732px; animation: lookR ${SECONDS}s linear forwards }
@keyframes lookL { 0%, 58% { opacity: 0 } 60%, 66% { opacity: 1 } 68%, 100% { opacity: 0 } }
@keyframes lookR { 0%, 67% { opacity: 0 } 69%, 75% { opacity: 1 } 77%, 100% { opacity: 0 } }
.badge { position: absolute; left: 28px; top: 24px; background: rgba(11,31,77,.85); color: #fff; padding: 10px 20px; border-radius: 30px; font-size: 22px; font-weight: 700 }
.bar { position: absolute; left: 0; right: 0; bottom: 0; height: 110px; background: rgba(11,31,77,.9) }
.cap { position: absolute; left: 60px; right: 60px; bottom: 30px; color: #fff; font-size: 42px; font-weight: 700; opacity: 0 }
.c1 { animation: c1 ${SECONDS}s linear forwards } .c2 { animation: c2 ${SECONDS}s linear forwards }
.c3 { animation: c3 ${SECONDS}s linear forwards } .c4 { animation: c4 ${SECONDS}s linear forwards }
@keyframes c1 { 0%, 27% { opacity: 1 } 29%, 100% { opacity: 0 } }
@keyframes c2 { 0%, 28% { opacity: 0 } 30%, 56% { opacity: 1 } 58%, 100% { opacity: 0 } }
@keyframes c3 { 0%, 57% { opacity: 0 } 59%, 77% { opacity: 1 } 79%, 100% { opacity: 0 } }
@keyframes c4 { 0%, 78% { opacity: 0 } 80%, 100% { opacity: 1 } }
</style></head><body>
<div class="road-h"></div><div class="road-v"></div><div class="dash-h"></div><div class="dash-v"></div><div class="dash-v2"></div>
<div class="stop-line"></div><div class="post"></div><div class="sign">${pare(84)}</div>
<div class="cross">${carSvg('#dc2626')}</div>
<div class="car">${carSvg('#2563eb')}</div>
<div class="look l">◀</div><div class="look r">▶</div>
<div class="badge">Video de ejemplo · Aula Digital</div>
<div class="bar"></div>
<div class="cap c1">1. Al ver la señal de PARE, reduzca la velocidad</div>
<div class="cap c2">2. Deténgase por completo antes de la línea</div>
<div class="cap c3">3. Mire a ambos lados</div>
<div class="cap c4">4. Continúe solo cuando sea seguro</div>
</body></html>`
{
  const frames = mkdtempSync(join(tmpdir(), 'aula-demo-'))
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } })
  await page.setContent(videoHtml)
  await page.evaluate(() => document.getAnimations().forEach((a) => a.pause()))
  for (let i = 0; i < SECONDS * FPS; i++) {
    const ms = (i * 1000) / FPS
    await page.evaluate((t) => document.getAnimations().forEach((a) => (a.currentTime = t)), ms)
    await page.screenshot({ path: join(frames, `f${String(i).padStart(4, '0')}.png`) })
  }
  await page.close()
  execFileSync('ffmpeg', [
    '-y', '-loglevel', 'error', '-framerate', String(FPS), '-i', join(frames, 'f%04d.png'),
    '-c:v', 'libvpx-vp9', '-b:v', '0', '-crf', '38', '-row-mt', '1', '-deadline', 'good', '-pix_fmt', 'yuv420p',
    join(OUT, 'video-pare.webm'),
  ])
  rmSync(frames, { recursive: true, force: true })
}

await browser.close()
for (const f of ['pare.png', 'ceda.png', 'lectura.pdf', 'video-pare.webm']) {
  console.log(`${f}: ${(statSync(join(OUT, f)).size / 1024).toFixed(0)} KB`)
}
