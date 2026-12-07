// Imprime las novedades de una versión (sección «## 1.0.0» de docs/NOVEDADES.md).
// Las usa el flujo «Publicar versión»: se muestran en la página de la versión y en
// la ventana «Versión nueva» de la aplicación.
// Uso: node scripts/release-notes.mjs 1.0.0
import { readFileSync } from 'node:fs'

export function notesFor(markdown, version) {
  const lines = markdown.split(/\r?\n/)
  const start = lines.findIndex((l) => l.trim().replace(/^##\s+v?/, '') === version && l.startsWith('## '))
  if (start < 0) return ''
  const end = lines.findIndex((l, i) => i > start && l.startsWith('## '))
  return lines
    .slice(start + 1, end < 0 ? undefined : end)
    .join('\n')
    .trim()
}

if (process.argv[1]?.endsWith('release-notes.mjs')) {
  const version = process.argv[2]
  if (!version) {
    console.error('Indique la versión, por ejemplo: node scripts/release-notes.mjs 1.0.0')
    process.exit(1)
  }
  const notes = notesFor(readFileSync('docs/NOVEDADES.md', 'utf8'), version)
  if (!notes) {
    console.error(`No hay novedades para la versión ${version} en docs/NOVEDADES.md`)
    process.exit(1)
  }
  console.log(notes)
}
