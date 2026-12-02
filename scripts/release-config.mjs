// Configuración extra para compilar una versión publicada (tauri build --config …):
// dónde buscan las copias instaladas las versiones nuevas y si se firman los archivos
// del actualizador (solo con la clave privada, guardada como secreto en GitHub).
// Uso: node scripts/release-config.mjs dueño/repositorio true|false
const [repo, signed] = process.argv.slice(2)
if (!repo || !/^[\w.-]+\/[\w.-]+$/.test(repo)) {
  console.error('Indique el repositorio de las versiones, por ejemplo: dueño/aula-digital-versiones')
  process.exit(1)
}
const config = {
  bundle: { createUpdaterArtifacts: signed === 'true' },
  plugins: { updater: { endpoints: [`https://github.com/${repo}/releases/latest/download/latest.json`] } },
}
console.log(JSON.stringify(config, null, 2))
