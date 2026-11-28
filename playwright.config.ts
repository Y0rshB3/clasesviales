import { defineConfig } from '@playwright/test'

// Pruebas de extremo a extremo con el puente (aula-bridge): el MISMO núcleo de la
// aplicación, la interfaz real en Chromium (el motor de WebView2) y celulares simulados.
export default defineConfig({
  testDir: 'tests/e2e',
  timeout: 180_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  globalSetup: './tests/e2e/global-setup.ts',
  use: {
    baseURL: 'http://127.0.0.1:5199',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 2,
    locale: 'es-ES',
    trace: 'off',
    screenshot: 'only-on-failure',
    launchOptions: { args: ['--autoplay-policy=no-user-gesture-required'] },
  },
  webServer: {
    command: 'node scripts/start-bridge.mjs',
    url: 'http://127.0.0.1:5199/',
    reuseExistingServer: false,
    timeout: 60_000,
  },
})
