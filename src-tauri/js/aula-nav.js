// aula-nav.js — guion ÚNICO que Aula Digital inyecta en la ventana «navegador» (el navegador de la
// clase). Se ejecuta al crear cada documento, antes que los guiones de la página, en la página
// principal Y en todos sus marcos (initialization_script_for_all_frames).
//
// No usa ningún canal página → aplicación: Rust pregunta cada ~250 ms con
//   eval_with_callback("__aulaNav(CLAVE, 'poll', {…})")
// y la respuesta trae el estado de la página y las teclas reservadas que se pulsaron dentro.
//
// Qué garantiza (diseño §3.3):
//  1. Un documento nuevo no suena ni reproduce nada hasta que la aplicación lo diga.
//  2. «Solo para mí» es sin sonido, aunque la página quite el silencio.
//  3. Lo que se retuvo se reanuda al soltar; B pausa y al quitarla sigue en el mismo segundo.
//  4. «Solo el video»: el video más grande ocupa toda la ventana y lo demás se oculta
//     (también en páginas con CSP estricta: la hoja de estilos es «construida»).
//  5. Cuando el video termina en modo «solo el video», nada más arranca solo (una lista de
//     videos no pasa al siguiente en el proyector) hasta que el profesor pulse «Reproducir»
//     en Mi pantalla. Un clic dentro de la página no basta: el núcleo pausaría lo que arranque.
//  6. Las teclas del presentador (AvPág / RePág) y las de emergencia (B y «.») llegan a la
//     aplicación aunque el foco esté dentro de la página o de uno de sus marcos.
//  7. Una sola vista: sin ventanas nuevas, sin diálogos que bloqueen, sin «¿salir de la página?».
//  8. Los marcos de otro sitio (reproductores incrustados) obedecen lo mismo: el marco de arriba
//     les pasa el estado y las órdenes con postMessage y ellos informan su video hacia arriba.
//
// Reglas del guion: nunca lanza excepciones hacia Rust; nunca usa innerHTML ni eval (Trusted
// Types); nunca toca window.ipc, chrome.webview ni __TAURI_INTERNALS__.
//
// La CLAVE la pone la aplicación al crear la ventana (una distinta cada vez). Sin ella, la página
// no puede dar órdenes al guion ni fingir teclas del presentador.
;(function () {
  'use strict'
  if (window.__aulaNav) return
  var KEY = '__AULA_NAV_CLAVE__'
  var TAG = '__aula_nav__'
  var TOP = true
  try {
    TOP = window.top === window
  } catch (e) {
    TOP = false
  }
  // Identidad de ESTE documento: la aplicación la usa para no dar órdenes al documento viejo
  // mientras carga el nuevo.
  var DOC = Math.random().toString(36).slice(2) + Date.now().toString(36)

  // ---------- Estado que manda la aplicación ----------
  // AL CREAR CADA DOCUMENTO: retenido y sin sonido, hasta que la aplicación diga otra cosa.
  var hold = true // nada se reproduce (ventana oculta, tecla B)
  var sound = false // con sonido (solo cuando los alumnos lo ven)
  var cinema = false // «solo el video»
  var clicker = false // AvPág / RePág pasan de punto (solo cuando los alumnos ven la página)
  var ended = false // el video terminó en modo «solo el video»: nada más arranca solo
  var endedAt = 0 // cuándo cambió `ended` (vale el cambio más reciente, venga de donde venga)
  var blocked = [] // quisieron reproducir mientras estaba retenido: se reanudan al soltar
  var known = [] // elementos de audio o video que no están en el documento (new Audio())
  var wantPlay = null // orden del profesor: true reproducir / false pausar / null no ha dicho nada
  var playSeq = 0 // número de la última orden «Reproducir» recibida
  var playDone = 0 // número de la última orden cumplida
  var kicks = 0 // clics de arranque dados en este documento
  var kickAt = 0
  var keys = [] // teclas reservadas pendientes de entregar
  var child = null // { win, status, at }: el mejor video informado por un marco hijo
  var lastAct = 0 // última actividad real del profesor dentro de la página
  var playErr = null

  function now() {
    return Date.now()
  }
  function noop() {}

  // ---------- 1. Audio y video: retener y silenciar ----------
  var MEDIA = window.HTMLMediaElement && window.HTMLMediaElement.prototype
  var realPlay = MEDIA && MEDIA.play
  var realPause = MEDIA && MEDIA.pause

  function mute(m) {
    try {
      if (!m.muted) {
        m.muted = true
        m.__aulaMuted = true // lo calló la aplicación, no la página: se devuelve al dar sonido
      }
    } catch (e) {}
  }
  function unmuteOurs(list) {
    for (var i = 0; i < list.length; i++) {
      if (list[i].__aulaMuted) {
        list[i].__aulaMuted = false
        try {
          list[i].muted = false
        } catch (e) {}
      }
    }
  }
  function remember(m) {
    if (blocked.indexOf(m) < 0) blocked.push(m)
  }
  function note(m) {
    try {
      if (m.isConnected === false && known.indexOf(m) < 0) {
        known.push(m)
        if (known.length > 40) known.shift()
      }
    } catch (e) {}
  }
  function pauseNow(m) {
    try {
      realPause.call(m)
    } catch (e) {}
  }
  function playNow(m) {
    try {
      var p = realPlay.call(m)
      if (p && p.catch) {
        p.catch(function (e) {
          playErr = String(e && e.name)
        })
      }
    } catch (e) {}
  }

  if (MEDIA && realPlay && realPause) {
    MEDIA.play = function () {
      note(this)
      if (hold || ended) {
        if (hold) remember(this)
        return Promise.resolve()
      }
      if (!sound) mute(this)
      return realPlay.apply(this, arguments)
    }
    // El atributo autoplay no pasa por play(): se atrapa el suceso (no burbujea, pero sí se captura).
    document.addEventListener(
      'play',
      function (e) {
        var m = e.target
        if (!m || typeof m.pause !== 'function') return
        if (hold || ended) {
          mute(m) // primero callar, después pausar
          if (hold) remember(m)
          pauseNow(m)
        } else if (!sound) mute(m)
      },
      true,
    )
    document.addEventListener(
      'volumechange',
      function (e) {
        var m = e.target
        if (m && 'muted' in m && !sound && !m.muted) mute(m)
      },
      true,
    )
    // El video principal terminó: en modo «solo el video» no arranca nada más por su cuenta.
    document.addEventListener(
      'ended',
      function (e) {
        var m = e.target
        if (cinema && m && m.tagName === 'VIDEO' && m.__aulaPicked) {
          setEnded(true)
          if (!TOP) report()
        }
      },
      true,
    )
  }

  // Raíces de sombra (componentes web): se buscan cada 2 s, no en cada consulta.
  var shadows = []
  var shadowsAt = 0
  function collectShadows(root, depth) {
    if (depth > 4 || shadows.length > 200) return
    var all = root.querySelectorAll('*')
    for (var i = 0; i < all.length; i++) {
      var s = all[i].shadowRoot
      if (s) {
        shadows.push(s)
        collectShadows(s, depth + 1)
      }
    }
  }
  function roots() {
    var t = now()
    if (t - shadowsAt > 2000) {
      shadowsAt = t
      shadows = []
      try {
        collectShadows(document, 0)
      } catch (e) {}
    }
    return shadows
  }
  function medias() {
    var out = []
    function add(list) {
      for (var i = 0; i < list.length; i++) if (out.indexOf(list[i]) < 0) out.push(list[i])
    }
    try {
      add(document.querySelectorAll('video,audio'))
      var r = roots()
      for (var i = 0; i < r.length; i++) add(r[i].querySelectorAll('video,audio'))
      add(known)
    } catch (e) {}
    return out
  }

  function setEnded(on) {
    if (ended === on) return
    ended = on
    endedAt = now()
    if (on) {
      // Lo que estuviera sonando además del video principal (anuncios, el siguiente de la lista).
      var l = medias()
      for (var i = 0; i < l.length; i++) if (!l[i].paused && !l[i].__aulaPicked) pauseNow(l[i])
    }
    relayState()
  }

  function applyMedia() {
    var l = medias()
    for (var i = 0; i < l.length; i++) {
      if (hold && !l[i].paused) {
        remember(l[i])
        pauseNow(l[i])
      }
      if (!sound) mute(l[i])
    }
    if (!hold) {
      var b = blocked.splice(0, blocked.length)
      // Si el profesor pausó, o el video ya terminó, no se reanuda solo.
      if (wantPlay !== false && !ended) {
        for (var k = 0; k < b.length; k++) {
          if (sound) unmuteOurs([b[k]])
          else mute(b[k])
          playNow(b[k])
        }
      }
    }
    if (sound && !hold) unmuteOurs(l)
  }

  // ---------- 2. El video principal ----------
  function area(el) {
    var r = el.getBoundingClientRect()
    var w = Math.min(r.right, innerWidth) - Math.max(r.left, 0)
    var h = Math.min(r.bottom, innerHeight) - Math.max(r.top, 0)
    return w > 0 && h > 0 ? w * h : 0
  }
  function pick() {
    var l = medias()
    var best = null
    var bs = 0
    for (var i = 0; i < l.length; i++) {
      var v = l[i]
      if (v.tagName !== 'VIDEO' || v.isConnected === false) continue
      if (v.readyState === 0 && !v.currentSrc && !v.src) continue // etiqueta vacía
      var s = area(v) + 1
      if (isFinite(v.duration) && v.duration > 0) s *= 1.5
      if (v.loop && v.muted && !v.controls && v.duration < 20) s *= 0.3 // vistas previas, fondos
      if (v.__aulaPicked) s *= 3 // no saltar de un video a otro sin motivo
      if (s > bs) {
        bs = s
        best = v
      }
    }
    for (var k = 0; k < l.length; k++) l[k].__aulaPicked = l[k] === best
    return best
  }
  function childFresh() {
    return child && now() - child.at < 3000 ? child : null
  }
  function localStatus() {
    var v = pick()
    if (!v) return null
    return {
      t: +v.currentTime.toFixed(2),
      d: isFinite(v.duration) && v.duration > 0 ? +v.duration.toFixed(2) : null,
      paused: !!v.paused,
      ended: !!v.ended,
      muted: !!v.muted,
      vol: +v.volume,
      w: v.videoWidth,
      h: v.videoHeight,
      area: area(v),
      err: v.error ? v.error.code : null,
    }
  }
  // El video de este documento o, si no tiene, el que informa un marco hijo.
  function bestVideo() {
    var s = localStatus()
    if (s) return s
    var c = childFresh()
    if (c && c.status.video) {
      var o = {}
      for (var k in c.status.video) o[k] = c.status.video[k]
      o.inFrame = true
      return o
    }
    return null
  }
  function playingCount(loudOnly) {
    var l = medias()
    var n = 0
    for (var i = 0; i < l.length; i++) if (!l[i].paused && !l[i].ended && (!loudOnly || !l[i].muted)) n++
    var c = childFresh()
    if (c) n += (loudOnly ? c.status.loud : c.status.playing) || 0
    return n
  }

  // ---------- 3. «Solo el video» ----------
  var CSS =
    'html.aula-cine,html.aula-cine body{background:#000!important;overflow:hidden!important}' +
    'html.aula-cine *{visibility:hidden!important}' +
    'html.aula-cine .aula-keep{visibility:visible!important;position:fixed!important;left:0!important;top:0!important;' +
    'width:100vw!important;height:100vh!important;max-width:none!important;max-height:none!important;margin:0!important;' +
    'border:0!important;padding:0!important;z-index:2147483647!important;background:#000!important;object-fit:contain!important;' +
    'transform:none!important;opacity:1!important}' +
    // Un antepasado con transform, filter o contain atrapa a los hijos «fixed»: se neutraliza.
    'html.aula-cine .aula-path{transform:none!important;filter:none!important;perspective:none!important;contain:none!important;' +
    'will-change:auto!important;overflow:visible!important;clip-path:none!important;opacity:1!important}'
  var KEEP = {
    visibility: 'visible',
    position: 'fixed',
    left: '0',
    top: '0',
    width: '100vw',
    height: '100vh',
    'max-width': 'none',
    'max-height': 'none',
    margin: '0',
    'z-index': '2147483647',
    background: '#000',
    'object-fit': 'contain',
    transform: 'none',
    opacity: '1',
  }
  var PATH = { transform: 'none', filter: 'none', perspective: 'none', contain: 'none', 'will-change': 'auto', overflow: 'visible', 'clip-path': 'none', opacity: '1' }
  var sheet = null
  var kept = null // elemento que ocupa la ventana ahora
  var inlined = [] // [elemento, propiedades] puestas a mano dentro de raíces de sombra

  function ensureSheet() {
    if (sheet) return
    // Hoja de estilos «construida»: NO la bloquea la CSP de la página (un <style> insertado sí,
    // cuando la página no permite estilos en línea: visto con `style-src 'self'`).
    try {
      sheet = new CSSStyleSheet()
      sheet.replaceSync(CSS)
      document.adoptedStyleSheets = Array.prototype.concat.call(document.adoptedStyleSheets || [], [sheet])
    } catch (e) {
      sheet = document.createElement('style')
      sheet.textContent = CSS
      ;(document.head || document.documentElement).appendChild(sheet)
    }
  }
  function mark(el, cls, props) {
    if (!el.classList) return
    el.classList.add(cls)
    // Dentro de una raíz de sombra no llegan las reglas del documento: propiedades a mano
    // (el CSSOM no lo bloquea la CSP).
    var root = el.getRootNode ? el.getRootNode() : document
    if (root !== document && el.style) {
      for (var k in props) el.style.setProperty(k, props[k], 'important')
      inlined.push([el, props])
    }
  }
  function clearCinema() {
    var old = document.querySelectorAll('.aula-keep,.aula-path')
    for (var i = 0; i < old.length; i++) old[i].classList.remove('aula-keep', 'aula-path')
    for (var j = 0; j < inlined.length; j++) {
      var el = inlined[j][0]
      el.classList.remove('aula-keep', 'aula-path')
      for (var k in inlined[j][1]) el.style.removeProperty(k)
    }
    inlined = []
    kept = null
  }
  function cinemaTarget() {
    var v = pick()
    if (v) return v
    var c = childFresh()
    if (c && c.status.video) {
      var fr = document.querySelectorAll('iframe')
      for (var i = 0; i < fr.length; i++) {
        try {
          if (fr[i].contentWindow === c.win) return fr[i]
        } catch (e) {}
      }
    }
    return null
  }
  function applyCinema() {
    var root = document.documentElement
    if (!root) return
    var target = cinema ? cinemaTarget() : null
    // Nada cambió (y la página no nos quitó las marcas): no se toca el documento.
    if (target === kept && (!target || (target.classList.contains('aula-keep') && root.classList.contains('aula-cine')))) return
    clearCinema()
    root.classList.toggle('aula-cine', !!target) // sin video no se oculta nada: la página se ve normal
    if (!target) return
    ensureSheet()
    kept = target
    mark(target, 'aula-keep', KEEP)
    var p = target.parentNode
    while (p && p !== document) {
      if (p.nodeType === 11) p = p.host // raíz de sombra → su elemento (ojo: <a> también tiene «host»)
      if (!p) break
      mark(p, 'aula-path', PATH)
      p = p.parentNode
    }
  }

  // ---------- 4. Órdenes sobre el video ----------
  function start(v) {
    if (sound) {
      v.__aulaMuted = false
      v.muted = false
    } else mute(v)
    playNow(v)
  }
  // Muchos reproductores no crean el <video> hasta que alguien pulsa su botón central.
  function kick() {
    var t = now()
    if (kicks >= 3 || t - kickAt < 1200 || document.readyState === 'loading') return
    kicks++
    kickAt = t
    clickAt(0.5, 0.5)
  }
  // Cumple la orden «Reproducir» pendiente. Se llama en cada consulta: el video puede aparecer
  // después de la orden (página que todavía carga, reproductor que se crea con un clic).
  function pump() {
    if (!(playSeq > playDone) || hold) return
    var v = pick()
    if (v) {
      if (!v.paused && !v.ended) {
        if (sound && v.muted) {
          v.__aulaMuted = false
          v.muted = false // el proveedor lo arrancó en silencio por su cuenta: se le da sonido
        }
        playDone = playSeq
      } else start(v)
      return
    }
    var c = childFresh()
    if (c && c.status.video) {
      // El video está en un marco: la orden ya bajó con el estado; él avisa cuando la cumple.
      if (c.status.played >= playSeq) playDone = playSeq
      return
    }
    if (TOP) kick() // los marcos solo dan el clic cuando se lo pide el de arriba
  }
  function video(a, val) {
    if (a === 'play') {
      wantPlay = true
      setEnded(false)
    } else if (a === 'pause') {
      wantPlay = false
      playDone = playSeq // ya no hay nada pendiente
    }
    var v = pick()
    if (!v) {
      // El video está en un marco. Pausar vale para todos; lo demás, solo para el marco del video
      // principal (una página con tres videos incrustados no los arranca a la vez).
      var c = childFresh()
      if (a === 'pause') down({ cmd: { a: a } })
      else if (c && c.status.video) down({ cmd: { a: a, v: val } }, c.win)
      else if (a === 'play' && TOP) kick()
      return 'sin-video'
    }
    if (a === 'play') {
      if (hold) {
        remember(v)
        return 'retenido'
      }
      start(v)
    } else if (a === 'pause') pauseNow(v)
    else if (a === 'seek' && isFinite(val)) v.currentTime = Math.max(0, Number(val))
    else if (a === 'seek_by' && isFinite(val)) v.currentTime = Math.max(0, v.currentTime + Number(val))
    else if (a === 'volume' && isFinite(val)) v.volume = Math.min(1, Math.max(0, Number(val)))
    return 'ok'
  }

  // ---------- 5. Estado: de la aplicación al documento y del documento a sus marcos ----------
  function stateMsg() {
    return { hold: hold, sound: sound, cinema: cinema, clicker: clicker, play: playSeq > playDone ? playSeq : 0, end: [ended, endedAt] }
  }
  // Mensaje a los marcos hijos (a todos, o solo a `only`).
  function down(msg, only) {
    msg.t = TAG
    msg.k = KEY
    for (var i = 0; i < window.length; i++) {
      try {
        if (!only || window[i] === only) window[i].postMessage(msg, '*')
      } catch (e) {}
    }
  }
  function relayState() {
    var s = stateMsg()
    if (!s.play) return down({ sync: s })
    // La orden «Reproducir» baja solo al marco del video principal.
    var c = childFresh()
    var quiet = stateMsg()
    quiet.play = 0
    for (var i = 0; i < window.length; i++) {
      try {
        window[i].postMessage({ t: TAG, k: KEY, sync: c && c.status.video && window[i] === c.win ? s : quiet }, '*')
      } catch (e) {}
    }
  }
  // Idempotente: la aplicación la repite en cada consulta.
  function sync(s) {
    if (!s) return
    var ch = hold !== !!s.hold || sound !== !!s.sound
    hold = !!s.hold
    sound = !!s.sound
    clicker = !!s.clicker
    // «Terminó»: vale el cambio más reciente (el de este documento, el de un marco o el que la
    // aplicación trae del documento anterior).
    if (s.end && s.end[1] > endedAt) {
      ended = !!s.end[0]
      endedAt = s.end[1]
    }
    if (s.play > playSeq) {
      // Orden nueva de «Reproducir».
      playSeq = s.play
      wantPlay = true
      if (ended) setEnded(false)
    }
    if (ch || blocked.length) applyMedia()
    else if (sound && !hold) unmuteOurs(medias())
    cinema = !!s.cinema
    applyCinema()
    pump()
    relayState()
  }

  // ---------- 6. Lo que lee la aplicación ----------
  function editable(t) {
    return !!t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))
  }
  function deepActive() {
    var a = document.activeElement
    try {
      while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement
    } catch (e) {}
    return a
  }
  function editing() {
    if (document.designMode === 'on') return true
    if (editable(deepActive())) return true
    var c = childFresh()
    return !!(c && c.status.editing)
  }
  function idle() {
    var last = lastAct
    var c = childFresh()
    if (c && c.status.act > last) last = c.status.act
    return last ? now() - last : null
  }
  function scroller() {
    return document.scrollingElement || document.documentElement
  }
  function state() {
    var r = scroller() || {}
    var max = Math.max(1, (r.scrollHeight || 0) - innerHeight)
    var nav = window.navigation
    return {
      doc: DOC,
      url: location.href,
      title: document.title,
      ready: document.readyState,
      scroll: +((r.scrollTop || 0) / max).toFixed(4),
      canBack: nav && typeof nav.canGoBack === 'boolean' ? nav.canGoBack : history.length > 1,
      canForward: nav && typeof nav.canGoForward === 'boolean' ? nav.canGoForward : false,
      hold: hold,
      sound: sound,
      cinema: !!kept,
      clicker: clicker,
      end: [ended, endedAt],
      blocked: blocked.length,
      editing: editing(),
      idle: idle(),
      played: playDone,
      playing: playingCount(false),
      loud: playingCount(true),
      playErr: playErr,
      video: bestVideo(),
    }
  }
  function drain() {
    var s = state()
    s.keys = keys.splice(0, keys.length)
    return JSON.stringify(s)
  }

  // ---------- 7. Órdenes de navegación (botones y «foto» de Mi pantalla) ----------
  function deepElementAt(x, y) {
    var el = document.elementFromPoint(x, y)
    try {
      for (var i = 0; el && el.shadowRoot && i < 8; i++) {
        var inner = el.shadowRoot.elementFromPoint(x, y)
        if (!inner || inner === el) break
        el = inner
      }
    } catch (e) {}
    return el
  }
  function isFrame(el) {
    return !!el && (el.tagName === 'IFRAME' || el.tagName === 'FRAME')
  }
  // Pasa una orden con coordenadas al marco que está en ese punto (coordenadas 0..1 del marco).
  function toFrame(el, x, y, cmd) {
    try {
      var r = el.getBoundingClientRect()
      if (!(r.width > 0 && r.height > 0)) return false
      cmd.x = Math.min(1, Math.max(0, (x - r.left) / r.width))
      cmd.y = Math.min(1, Math.max(0, (y - r.top) / r.height))
      el.contentWindow.postMessage({ t: TAG, k: KEY, cmd: cmd }, '*')
      return true
    } catch (e) {
      return false
    }
  }
  // El contenedor con barra más cercano al punto; si no hay, la página.
  function scrollTarget(el) {
    while (el && el !== document.body && el !== document.documentElement) {
      try {
        var cs = getComputedStyle(el)
        if (/(auto|scroll)/.test(cs.overflowY) && el.scrollHeight > el.clientHeight + 4) return el
      } catch (e) {}
      el = el.parentElement || (el.getRootNode && el.getRootNode().host) || null
    }
    return null
  }
  function scrollPages(pages) {
    var x = innerWidth / 2
    var y = innerHeight / 2
    var el = deepElementAt(x, y)
    if (isFrame(el) && toFrame(el, x, y, { a: 'scroll', v: pages })) return 'marco'
    var dy = pages * innerHeight
    var r = scroller()
    var box = r && r.scrollHeight > innerHeight + 4 ? null : scrollTarget(el)
    if (box) box.scrollBy({ top: pages * box.clientHeight, behavior: 'smooth' })
    else window.scrollBy({ top: dy, behavior: 'smooth' })
    return box ? 'caja' : 'pagina'
  }
  function wheel(fx, fy, dy) {
    var x = fx * innerWidth
    var y = fy * innerHeight
    var el = deepElementAt(x, y)
    if (isFrame(el) && toFrame(el, x, y, { a: 'wheel', v: dy })) return 'marco'
    if (el) {
      // Los mapas y visores se mueven con el suceso de la rueda: primero se les ofrece.
      var ev = new WheelEvent('wheel', { bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, deltaY: dy, deltaMode: 0 })
      if (!el.dispatchEvent(ev)) return 'suceso'
    }
    var box = scrollTarget(el)
    if (box) box.scrollTop += dy
    else window.scrollBy(0, dy)
    return box ? 'caja' : 'pagina'
  }
  // Clic del profesor sobre la «foto» de Mi pantalla (coordenadas 0..1). Es un clic sintético
  // (isTrusted = false): sirve para enlaces y botones normales; no cuenta como «gesto del usuario».
  function clickAt(fx, fy) {
    var x = fx * innerWidth
    var y = fy * innerHeight
    var e = deepElementAt(x, y)
    if (!e) return 'nada'
    if (isFrame(e)) return toFrame(e, x, y, { a: 'click' }) ? 'marco' : 'nada'
    var o = { bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, button: 0 }
    var seq = ['pointerover', 'mouseover', 'pointermove', 'mousemove', 'pointerdown', 'mousedown', 'pointerup', 'mouseup']
    for (var i = 0; i < seq.length; i++) {
      var C = seq[i].indexOf('pointer') === 0 && window.PointerEvent ? window.PointerEvent : window.MouseEvent
      try {
        e.dispatchEvent(new C(seq[i], o))
      } catch (x1) {}
    }
    if (editable(e) && typeof e.focus === 'function') e.focus()
    if (typeof e.click === 'function') e.click()
    else e.dispatchEvent(new MouseEvent('click', o))
    return e.tagName
  }

  // ---------- 8. Teclas reservadas con el foco DENTRO de la página ----------
  function pushKey(a) {
    if (TOP) {
      if (keys.length < 20) keys.push(a)
    } else {
      try {
        window.parent.postMessage({ t: TAG, k: KEY, key: a }, '*')
      } catch (e) {}
    }
  }
  function touch(e) {
    if (e.isTrusted) lastAct = now()
  }
  var acts = ['mousedown', 'mousemove', 'wheel', 'touchstart', 'keyup']
  for (var ai = 0; ai < acts.length; ai++) window.addEventListener(acts[ai], touch, { capture: true, passive: true })
  window.addEventListener(
    'keydown',
    function (e) {
      if (!e.isTrusted) return // la página no puede fingir teclas del presentador
      touch(e)
      if (e.ctrlKey || e.altKey || e.metaKey) return
      var k = e.key
      var a = null
      // AvPág / RePág pasan de punto solo cuando los alumnos ven la página; en «solo para mí»
      // desplazan la página, como en cualquier navegador.
      if (clicker && k === 'PageDown') a = 'next'
      else if (clicker && k === 'PageUp') a = 'prev'
      else if (k === 'b' || k === 'B' || k === '.') {
        var path = e.composedPath ? e.composedPath() : []
        if (!editable(path[0] || e.target) && !editable(deepActive()) && document.designMode !== 'on') a = 'blank'
      }
      if (!a) return
      if (!e.repeat) pushKey(a)
      e.preventDefault()
      e.stopImmediatePropagation()
    },
    true,
  )

  // ---------- 9. Una sola vista: sin ventanas nuevas ni diálogos que bloqueen ----------
  if (TOP) {
    window.open = function (u) {
      try {
        if (u) location.href = u
      } catch (e) {}
      return null
    }
  }
  function sameView(el) {
    var t = el && el.getAttribute && el.getAttribute('target')
    if (t && !/^_(self|top|parent)$/i.test(t)) el.setAttribute('target', TOP ? '_self' : '_top')
  }
  document.addEventListener(
    'click',
    function (e) {
      var a = e.target && e.target.closest ? e.target.closest('a[target],area[target]') : null
      if (a) sameView(a)
    },
    true,
  )
  document.addEventListener(
    'submit',
    function (e) {
      sameView(e.target)
    },
    true,
  )
  window.alert = noop
  window.confirm = function () {
    return true
  }
  window.prompt = function () {
    return null
  }
  window.print = noop
  // Ninguna página puede impedir que la aplicación la cierre o la cambie.
  window.addEventListener(
    'beforeunload',
    function (e) {
      e.stopImmediatePropagation()
    },
    true,
  )
  try {
    Object.defineProperty(window, 'onbeforeunload', {
      get: function () {
        return null
      },
      set: noop,
      configurable: true,
    })
  } catch (e) {}

  // ---------- 10. Marcos: órdenes hacia abajo, estado hacia arriba ----------
  function report() {
    if (TOP) return
    var v = bestVideo()
    var c = childFresh()
    var act = lastAct
    if (c && c.status.act > act) act = c.status.act
    var st = {
      video: v,
      played: playDone,
      playing: playingCount(false),
      loud: playingCount(true),
      editing: editing(),
      act: act,
      end: [ended, endedAt],
    }
    // Un marco sin nada que contar (anuncios, botones de compartir) no habla.
    if (!v && !st.playing && !st.editing && !act && !endedAt) return
    try {
      window.parent.postMessage({ t: TAG, k: KEY, status: st }, '*')
    } catch (e) {}
  }
  function run(c) {
    if (!c || typeof c.a !== 'string') return
    if (c.a === 'click') clickAt(Number(c.x), Number(c.y))
    else if (c.a === 'wheel') wheel(Number(c.x), Number(c.y), Number(c.v))
    else if (c.a === 'scroll') scrollPages(Number(c.v))
    else video(c.a, c.v)
  }
  window.addEventListener(
    'message',
    function (e) {
      var d = e.data
      if (!d || d.t !== TAG || d.k !== KEY) return
      // Los mensajes del guion no llegan a los guiones de la página (ni la clave con ellos).
      e.stopImmediatePropagation()
      var fromParent = false
      var fromChild = false
      try {
        fromParent = !TOP && e.source === window.parent
        fromChild = !!e.source && e.source !== window && e.source.parent === window
      } catch (x) {}
      if (fromParent) {
        if (d.sync) sync(d.sync)
        if (d.cmd) run(d.cmd)
        return
      }
      if (!fromChild) return
      if (d.key === 'blank' || d.key === 'next' || d.key === 'prev') pushKey(d.key)
      if (d.status) {
        var s = d.status
        var better = !child || child.win === e.source || now() - child.at >= 3000
        if (!better && s.video) better = !child.status.video || (s.video.area || 0) >= (child.status.video.area || 0)
        if (better) child = { win: e.source, status: s, at: now() }
        if (s.end && s.end[1] > endedAt) {
          // Terminó (o el profesor lo reanudó) dentro de un marco: vale para todo el documento.
          ended = !!s.end[0]
          endedAt = s.end[1]
          relayState()
        }
        if (cinema) applyCinema()
      }
    },
    true,
  )
  if (!TOP) {
    setInterval(function () {
      try {
        if (cinema) applyCinema()
        pump()
        report()
      } catch (e) {}
    }, 500)
  }

  // ---------- 11. La puerta de la aplicación ----------
  // Todo pasa por aquí y con la clave. `skip`: identidad del documento que la aplicación ya no
  // quiere (pidió otra dirección y todavía no cargó): ese documento no recibe órdenes.
  function entry(k, method, a, skip) {
    if (k !== KEY) return null
    if (skip && skip === DOC) return JSON.stringify({ doc: DOC, old: true })
    try {
      a = a || {}
      switch (method) {
        case 'poll':
          sync(a)
          return drain()
        case 'state':
          return JSON.stringify(state())
        case 'video':
          return video(a.a, a.v)
        case 'scroll':
          return scrollPages(Number(a.v))
        case 'wheel':
          return wheel(Number(a.x), Number(a.y), Number(a.v))
        case 'click':
          return clickAt(Number(a.x), Number(a.y))
        case 'back':
          history.back()
          return 'ok'
        case 'forward':
          history.forward()
          return 'ok'
      }
      return null
    } catch (e) {
      return JSON.stringify({ doc: DOC, exc: String(e) })
    }
  }
  try {
    Object.defineProperty(window, '__aulaNav', { value: entry, configurable: false, enumerable: false, writable: false })
  } catch (e) {}
})()
