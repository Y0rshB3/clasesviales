import { defineConfig } from '@playwright/test'

// Graba el video de demostración (docs/demo/). No forma parte de las pruebas normales:
//   npm run demo:video
export default defineConfig({
  testDir: 'tests/demo',
  timeout: 600_000,
  expect: { timeout: 15_000 },
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://127.0.0.1:5199',
    locale: 'es-ES',
    trace: 'off',
    launchOptions: { args: ['--autoplay-policy=no-user-gesture-required'] },
  },
  webServer: {
    command: 'node scripts/start-bridge.mjs --wifi-simulado 192.168.1.20',
    url: 'http://127.0.0.1:5199/',
    reuseExistingServer: false,
    timeout: 60_000,
  },
})
