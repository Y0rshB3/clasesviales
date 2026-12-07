// Pantalla de alumnos de la prueba de humo: informa las teclas que recibe y lo que cuenta el marco de terceros.
const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args)
window.addEventListener('keydown', (e) => {
  invoke('key', { k: e.key }).catch(() => {})
})
window.addEventListener('message', (e) => {
  if (e.data && e.data.marco) invoke('key', { k: 'MARCO ' + e.data.marco }).catch(() => {})
})
