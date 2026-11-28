// Une las grabaciones de la demostración (profesor, proyector y dos celulares)
// en un solo video 1920×1080 con subtítulos en español.
//
//   node scripts/compose-demo-video.mjs tmp-demo/grabacion/grabacion.json
//
// Lo llama tests/demo/grabar-demo.spec.ts al terminar (npm run demo:video).
// Genera en docs/demo/: el video completo (MP4), una portada (JPG) y un GIF corto.
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'

const manifestPath = resolve(process.argv[2] ?? 'tmp-demo/grabacion/grabacion.json')
const m = JSON.parse(readFileSync(manifestPath, 'utf8'))
const work = dirname(manifestPath)
const OUT = resolve('docs/demo')
mkdirSync(OUT, { recursive: true })

const font = (...candidates) => candidates.find((f) => existsSync(f)) ?? candidates.at(-1)
const BOLD = font(
  '/usr/share/fonts/opentype/inter/Inter-Bold.otf',
  '/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf',
  '/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf',
)
const REGULAR = font(
  '/usr/share/fonts/opentype/inter/Inter-Regular.otf',
  '/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf',
  '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf',
)

// Diseño (1920×1080).
const W = 1920
const H = 1080
const L = {
  teacher: { x: 24, y: 64, w: 1240, h: 775 },
  caption: { x: 24, y: 860, w: 1240, h: 196 },
  audience: { x: 1290, y: 64, w: 606, h: 341 },
  phones: [
    { x: 1316, y: 470, w: 262, h: 582 },
    { x: 1610, y: 470, w: 262, h: 582 },
  ],
}

function wrap(text, max) {
  const lines = []
  let line = ''
  for (const word of text.split(/\s+/)) {
    if ((line + ' ' + word).trim().length > max && line) {
      lines.push(line)
      line = word
    } else line = (line + ' ' + word).trim()
  }
  if (line) lines.push(line)
  return lines.join('\n')
}

// Los textos van en archivos: así no hace falta escapar tildes, comas ni comillas.
let n = 0
function textFile(text) {
  const f = join(work, `texto-${n++}.txt`)
  writeFileSync(f, text)
  return f.replace(/\\/g, '/').replace(/:/g, '\\:')
}
const fontArg = (f) => f.replace(/\\/g, '/').replace(/:/g, '\\:')

function label(text, x, y, size = 26, color = 'white@0.92', file = BOLD) {
  return `drawtext=fontfile='${fontArg(file)}':textfile='${textFile(text)}':x=${x}:y=${y}:fontsize=${size}:fontcolor=${color}`
}

const filters = []
const v = m.videos
const inputs = [v.profesor, v.proyector, v.ana, v.luis]
const boxes = [L.teacher, L.audience, ...L.phones]
inputs.forEach((inp, i) => {
  const b = boxes[i]
  filters.push(`[${i}:v]setpts=PTS-STARTPTS+${inp.start.toFixed(3)}/TB,fps=25,scale=${b.w}:${b.h}:flags=lanczos,format=yuv420p[v${i}]`)
})

const bg = [
  `color=c=0x0b1220:s=${W}x${H}:r=25:d=${m.duration.toFixed(2)}`,
  // Marcos de las ventanas y de los celulares.
  `drawbox=x=${L.teacher.x - 3}:y=${L.teacher.y - 3}:w=${L.teacher.w + 6}:h=${L.teacher.h + 6}:color=0x334155:t=3`,
  `drawbox=x=${L.audience.x - 3}:y=${L.audience.y - 3}:w=${L.audience.w + 6}:h=${L.audience.h + 6}:color=0x334155:t=3`,
  ...L.phones.map((p) => `drawbox=x=${p.x - 9}:y=${p.y - 9}:w=${p.w + 18}:h=${p.h + 18}:color=0x1e293b:t=fill`),
  label('Mi pantalla · lo que ve el profesor', L.teacher.x, 20),
  label('Proyector · lo que ven los alumnos', L.audience.x, 20),
  label('Celular de Ana', L.phones[0].x, 426, 24),
  label('Celular de Luis', L.phones[1].x, 426, 24),
  // Recuadro de los subtítulos.
  `drawbox=x=${L.caption.x}:y=${L.caption.y}:w=${L.caption.w}:h=${L.caption.h}:color=0x1d4ed8:t=fill`,
]
filters.push(bg.join(',') + '[bg]')
filters.push(`[bg][v0]overlay=${L.teacher.x}:${L.teacher.y}[s0]`)
filters.push(`[s0][v1]overlay=${L.audience.x}:${L.audience.y}[s1]`)
filters.push(`[s1][v2]overlay=${L.phones[0].x}:${L.phones[0].y}[s2]`)
filters.push(`[s2][v3]overlay=${L.phones[1].x}:${L.phones[1].y}[s3]`)

const caps = m.captions.map((c, i) => ({ ...c, end: m.captions[i + 1]?.t ?? m.duration }))
const capFilters = caps.flatMap((c, i) => {
  const on = `enable='between(t,${c.t.toFixed(2)},${c.end.toFixed(2)})'`
  const step = `${i + 1} / ${caps.length}`
  return [
    `drawtext=fontfile='${fontArg(REGULAR)}':textfile='${textFile(step)}':x=${L.caption.x + L.caption.w - 120}:y=${L.caption.y + 26}:fontsize=22:fontcolor=0xbfdbfe:${on}`,
    // Títulos de una sola línea: si no cabe, se achica la letra.
    `drawtext=fontfile='${fontArg(BOLD)}':textfile='${textFile(c.title)}':x=${L.caption.x + 34}:y=${L.caption.y + 30}:fontsize=${c.title.length > 48 ? 34 : 40}:fontcolor=white:${on}`,
    `drawtext=fontfile='${fontArg(REGULAR)}':textfile='${textFile(wrap(c.sub, 78))}':x=${L.caption.x + 34}:y=${L.caption.y + 98}:fontsize=27:fontcolor=0xdbeafe:line_spacing=10:${on}`,
  ]
})
filters.push(`[s3]${capFilters.join(',')}[out]`)

const graph = join(work, 'filtro.txt')
writeFileSync(graph, filters.join(';\n'))
const mp4 = join(OUT, 'demo-aula-digital.mp4')
const args = ['-y', '-loglevel', 'error']
for (const inp of inputs) args.push('-i', inp.path)
args.push(
  '-filter_complex_script', graph, '-map', '[out]', '-t', m.duration.toFixed(2),
  '-c:v', 'libx264', '-preset', 'slow', '-crf', '26', '-tune', 'stillimage', '-pix_fmt', 'yuv420p', '-r', '25',
  '-movflags', '+faststart', mp4,
)
console.log('Componiendo el video…')
execFileSync('ffmpeg', args, { stdio: 'inherit' })

// Portada: el momento en que se revela la respuesta.
const reveal = caps.find((c) => c.title.startsWith('Al revelar')) ?? caps[Math.floor(caps.length / 2)]
const poster = join(OUT, 'portada.jpg')
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-ss', (reveal.t + 2.5).toFixed(2), '-i', mp4, '-frames:v', '1', '-q:v', '3', poster])

// GIF corto (para el README): de las preguntas con celular hasta revelar.
const from = caps.find((c) => c.title.startsWith('Preguntas con el celular')) ?? caps[0]
const to = caps.find((c) => c.title.startsWith('Al terminar')) ?? caps.at(-1)
const gif = join(OUT, 'demo-preguntas.gif')
const palette = join(work, 'paleta.png')
const seg = ['-ss', from.t.toFixed(2), '-t', (to.t - from.t).toFixed(2), '-i', mp4]
const scale = 'fps=7,scale=960:-1:flags=lanczos'
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', ...seg, '-vf', `${scale},palettegen=max_colors=128:stats_mode=diff`, palette])
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', ...seg, '-i', palette, '-lavfi', `${scale}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle`, gif])

for (const f of [mp4, poster, gif]) console.log(`${f}: ${(statSync(f).size / 1024 / 1024).toFixed(1)} MB`)
