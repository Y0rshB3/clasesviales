// Mi pantalla de la prueba de humo.
// 1) Informa a Rust cada tecla que recibe (para comprobar quién tiene el foco).
// 2) Lee materiales por aula:// igual que la aplicación de verdad: fetch con rangos, pdf.js,
//    <video> y la foto de lo proyectado. Cada comprobación deja su resultado en window.pruebas.
const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args)
window.addEventListener('keydown', (e) => {
  document.getElementById('k').textContent += e.key + ' '
  invoke('key', { k: e.key }).catch(() => {})
})

// Igual que shared/platform.ts: http://aula.localhost/<id> en Windows, aula://localhost/<id> en los demás.
const AULA = navigator.userAgent.includes('Windows') ? 'http://aula.localhost/' : 'aula://localhost/'
window.pruebas = {}
const guardar = (nombre, f) => {
  delete window.pruebas[nombre]
  f().then(
    (r) => (window.pruebas[nombre] = r),
    (e) => (window.pruebas[nombre] = { error: String((e && e.message) || e) }),
  )
  return 1
}

// Lo que pdf.js hace por dentro: fetch (con CORS) del archivo entero y de un trozo, leyendo cabeceras.
window.probarAula = () =>
  guardar('aula', async () => {
    const todo = await fetch(AULA + 'lectura.pdf')
    const cuerpo = await todo.arrayBuffer()
    const parte = await fetch(AULA + 'lectura.pdf', { headers: { Range: 'bytes=100-199' } })
    const trozo = await parte.arrayBuffer()
    return {
      status: todo.status,
      bytes: cuerpo.byteLength,
      rangos: todo.headers.get('Accept-Ranges'),
      parcial: parte.status,
      rango: parte.headers.get('Content-Range'),
      trozo: trozo.byteLength,
    }
  })

// pdf.js de verdad (el paquete de la aplicación). `opciones` permite forzar la lectura por trozos.
window.probarPdf = (opciones) =>
  guardar('pdf', async () => {
    const pdfjs = await import('./pdfjs/pdf.min.mjs')
    pdfjs.GlobalWorkerOptions.workerSrc = new URL('./pdfjs/pdf.worker.min.mjs', import.meta.url).href
    const doc = await pdfjs.getDocument({ url: AULA + 'lectura.pdf', ...(opciones || {}) }).promise
    const pagina = await doc.getPage(doc.numPages)
    const texto = await pagina.getTextContent()
    return { paginas: doc.numPages, letras: texto.items.map((i) => i.str).join(' ').length }
  })

// <video> de un material, con un salto casi al final (peticiones con Range, sin CORS).
window.probarVideo = () =>
  guardar(
    'video',
    () =>
      new Promise((ok, mal) => {
        const v = document.getElementById('v')
        v.onerror = () => mal('error de video ' + (v.error && v.error.code))
        v.onloadedmetadata = () => (v.currentTime = Math.max(0, v.duration - 1))
        v.onseeked = () => ok({ duracion: v.duration, t: v.currentTime, ancho: v.videoWidth })
        v.src = AULA + 'video.webm'
        setTimeout(() => mal('sin respuesta'), 8000)
      }),
  )

// La foto de lo que proyecta el navegador de la clase: con fetch y como <img>.
window.probarFoto = () =>
  guardar('foto', async () => {
    const r = await fetch(AULA + '~navegador', { cache: 'no-store' })
    const bytes = (await r.arrayBuffer()).byteLength
    const img = document.getElementById('foto')
    const cargo = await new Promise((ok) => {
      img.onload = () => ok(true)
      img.onerror = () => ok(false)
      img.src = AULA + '~navegador?r=' + Date.now()
    })
    return { status: r.status, tipo: r.headers.get('Content-Type'), bytes, img: cargo, ancho: img.naturalWidth }
  })
