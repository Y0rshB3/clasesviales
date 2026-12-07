// Verifica que la Pantalla de alumnos no cargue código de Mi pantalla (ADR-04).
// Recorre los módulos que carga audience.html y busca textos que solo existen en src/.
import { readFileSync, existsSync } from 'node:fs'
import { join, dirname } from 'node:path'

const dist = process.argv[2] ?? 'dist'
const html = readFileSync(join(dist, 'audience.html'), 'utf8')
const start = [...html.matchAll(/(?:src|href)="\/?([^"]+\.js)"/g)].map((m) => m[1])
const seen = new Set()
const queue = [...start]
while (queue.length) {
  const f = queue.pop()
  if (seen.has(f)) continue
  seen.add(f)
  const code = readFileSync(join(dist, f), 'utf8')
  // Solo importaciones estáticas: las dinámicas no se cargan en la ventana de alumnos.
  for (const m of code.matchAll(/(?:^|[;\n}])\s*import\s*(?:[^'"()]*?from\s*)?["'](\.\/[^"']+\.js)["']/g)) {
    const next = join(dirname(f), m[1]).replace(/\\/g, '/')
    if (existsSync(join(dist, next))) queue.push(next)
  }
}
const forbidden = [
  'Mis notas',
  'Notas de la clase',
  'Asistente IA',
  'classroom.start',
  'settings.setGeminiKey',
  'Terminar clase',
  'Respuestas por alumno',
  // Navegador de la clase: los controles y la dirección son solo de Mi pantalla.
  'browser.open',
  'browser.go',
  'browser.command',
  'classroom.linkMode',
  'links.inspect',
  'Mostrar a los alumnos',
  'Ver solo yo',
  '~navegador',
]
const problems = []
for (const f of seen) {
  const code = readFileSync(join(dist, f), 'utf8')
  for (const word of forbidden) if (code.includes(word)) problems.push(`${f} contiene «${word}»`)
}
console.log(`Pantalla de alumnos: ${seen.size} archivos JS revisados: ${[...seen].join(', ')}`)
if (problems.length) {
  console.error('ERROR: la pantalla de alumnos incluye código privado:\n' + problems.join('\n'))
  process.exit(1)
}
console.log('OK: la pantalla de alumnos no incluye código de Mi pantalla.')
