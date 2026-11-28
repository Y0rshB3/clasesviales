// Prueba Aula Digital en el navegador, sin instalar nada en Windows:
//
//   npm run demo            (sigue con los datos de la vez anterior)
//   npm run demo -- --nuevo (empieza de cero, con la pantalla de bienvenida)
//
// Usa el MISMO núcleo que la aplicación de escritorio (el puente de pruebas) y la
// interfaz real. Los celulares conectados al mismo WiFi que este equipo pueden
// responder las preguntas de verdad. Necesita Node.js y Rust (ver README).
import { execSync, spawn } from 'node:child_process'
import { existsSync, mkdirSync, rmSync } from 'node:fs'

const DATA = 'tmp-demo/datos'
const PORT = 5199
const exe = process.platform === 'win32' ? 'target/debug/aula-bridge.exe' : 'target/debug/aula-bridge'

if (process.argv.includes('--nuevo')) rmSync(DATA, { recursive: true, force: true })
mkdirSync(DATA, { recursive: true })

const run = (cmd) => execSync(cmd, { stdio: 'inherit' })
if (!existsSync('node_modules')) run('npm ci')
if (!existsSync('dist-bridge/index.html') || process.argv.includes('--compilar')) {
  console.log('Preparando la interfaz…')
  run('npm run build:bridge')
}
if (!existsSync(exe) || process.argv.includes('--compilar')) {
  console.log('Compilando el núcleo (la primera vez tarda unos minutos)…')
  run('cargo build -p aula-bridge')
}

const child = spawn(exe, ['--port', String(PORT), '--data', DATA, '--dist', 'dist-bridge'], { stdio: ['ignore', 'ignore', 'inherit'] })
const stop = () => child.kill()
process.on('SIGINT', stop)
process.on('SIGTERM', stop)
child.on('exit', (code) => process.exit(code ?? 0))

setTimeout(() => {
  const url = `http://127.0.0.1:${PORT}`
  console.log(`
  Aula Digital · demostración en el navegador
  ───────────────────────────────────────────
  1. Mi pantalla (profesor):  ${url}/
  2. Proyector (alumnos):     ${url}/audience.html
     Ábrala en otra ventana, al lado de la primera.
  3. En Mi pantalla pulse «Probar con una clase de ejemplo» y después «Iniciar clase».
  4. Celulares: en la clase pulse «Activar» y escanee el QR con un celular
     conectado al mismo WiFi que este equipo.

  Los datos se guardan en ${DATA}/. Para terminar: Ctrl + C.
`)
}, 800)
