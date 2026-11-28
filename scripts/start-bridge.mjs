// Inicia el puente de pruebas con datos nuevos (usado por Playwright).
import { spawn } from 'node:child_process'
import { rmSync, mkdirSync } from 'node:fs'

const data = 'tmp-e2e/datos'
rmSync(data, { recursive: true, force: true })
mkdirSync('tmp-e2e', { recursive: true })
const exe = process.platform === 'win32' ? 'target/debug/aula-bridge.exe' : 'target/debug/aula-bridge'
// Argumentos extra (por ejemplo --wifi-simulado 192.168.1.20) se pasan al puente.
const child = spawn(exe, ['--port', '5199', '--data', data, '--dist', 'dist-bridge', ...process.argv.slice(2)], { stdio: 'inherit' })
const stop = () => child.kill()
process.on('SIGINT', stop)
process.on('SIGTERM', stop)
child.on('exit', (code) => process.exit(code ?? 0))
