// @ts-check
// Página del alumno: liviana, sin librerías y compatible con navegadores antiguos.
(function () {
  'use strict';
  var TOKEN_KEY = 'aula.token';
  var views = ['join', 'wait', 'question', 'result', 'bye', 'offline'];
  var ws = null;
  var token = load(TOKEN_KEY);
  var joined = false;
  var finished = false;
  var retry = 0;
  var timerId = null;
  var params = new URLSearchParams(location.search);
  var pending = null; // { pin, name } mientras se espera la respuesta del servidor

  function $(id) { return /** @type {HTMLElement} */ (document.getElementById(id)); }
  function load(k) { try { return localStorage.getItem(k); } catch (e) { return null; } }
  function save(k, v) { try { if (v) localStorage.setItem(k, v); else localStorage.removeItem(k); } catch (e) {} }
  function show(name) {
    views.forEach(function (v) { $('v-' + v).hidden = v !== name; });
  }
  function send(obj) { if (ws && ws.readyState === 1) ws.send(JSON.stringify(obj)); }

  function connect() {
    var proto = location.protocol === 'https:' ? 'wss://' : 'ws://';
    ws = new WebSocket(proto + location.host + '/ws');
    ws.onopen = function () {
      retry = 0;
      if (token) send({ t: 'join', pin: '', name: '', token: token });
      else if (pending) send({ t: 'join', pin: pending.pin, name: pending.name, token: null });
      else showJoin();
    };
    ws.onmessage = function (ev) {
      var m;
      try { m = JSON.parse(ev.data); } catch (e) { return; }
      handle(m);
    };
    ws.onclose = function () {
      ws = null;
      if (finished) return;
      if (joined || token) show('offline');
      retry = Math.min(retry + 1, 6);
      setTimeout(connect, 500 * retry);
    };
  }

  function showJoin() {
    var pin = params.get('pin');
    if (pin) /** @type {HTMLInputElement} */ ($('pin')).value = pin.replace(/\D/g, '').slice(0, 4);
    show('join');
    var target = pin ? $('name') : $('pin');
    setTimeout(function () { target.focus(); }, 50);
  }

  function handle(m) {
    switch (m.t) {
      case 'joined':
        joined = true; pending = null; token = m.token; save(TOKEN_KEY, token);
        $('who').textContent = m.name;
        break;
      case 'error':
        if (m.code === 'removed') { finish('El profesor te quitó de la actividad.'); return; }
        var hadToken = !!token && !pending;
        token = null; save(TOKEN_KEY, null);
        showJoin();
        // Una ficha vieja (de otra clase) no es un error del alumno: solo se pide entrar de nuevo.
        $('join-error').textContent = hadToken ? '' : m.message;
        pending = null;
        break;
      case 'waiting':
        $('who').textContent = m.name;
        $('wait-name').textContent = m.name;
        show('wait');
        break;
      case 'question': renderQuestion(m); break;
      case 'result': renderResult(m); break;
      case 'bye': finish(m.message); break;
    }
  }

  function finish(text) {
    finished = true; token = null; save(TOKEN_KEY, null);
    $('bye-text').textContent = text || '';
    show('bye');
    if (ws) ws.close();
  }

  function renderQuestion(m) {
    clearInterval(timerId);
    $('q-text').textContent = m.text;
    var box = $('q-options');
    box.innerHTML = '';
    m.options.forEach(function (o, i) {
      var b = document.createElement('button');
      b.type = 'button';
      b.className = 'opt' + (m.answered === i ? ' chosen' : '');
      b.disabled = m.answered !== null || m.closed;
      b.setAttribute('aria-label', 'Opción ' + o.label + ': ' + o.text);
      var l = document.createElement('span'); l.className = 'l'; l.textContent = o.label;
      var t = document.createElement('span'); t.textContent = o.text;
      b.appendChild(l); b.appendChild(t);
      b.onclick = function () {
        Array.prototype.forEach.call(box.children, function (c) { c.disabled = true; });
        b.classList.add('chosen');
        $('q-status').textContent = 'Enviando…';
        send({ t: 'answer', activity: m.activity, option: i });
      };
      box.appendChild(b);
    });
    var status = m.answered !== null ? '¡Respuesta enviada! Espera los resultados.'
      : m.closed ? 'Las respuestas están cerradas.' : 'Toca una opción para responder.';
    $('q-status').textContent = status;
    var timer = $('q-timer');
    if (m.secondsLeft !== null && !m.closed && m.answered === null) {
      var left = m.secondsLeft;
      timer.hidden = false;
      timer.textContent = left + ' s';
      timerId = setInterval(function () {
        left = Math.max(0, left - 1);
        timer.textContent = left + ' s';
        if (left === 0) clearInterval(timerId);
      }, 1000);
    } else {
      timer.hidden = true;
    }
    show('question');
  }

  function renderResult(m) {
    clearInterval(timerId);
    var icon = $('r-icon'), title = $('r-title'), detail = $('r-detail');
    icon.className = 'big-icon';
    if (m.isPoll) {
      icon.textContent = '🙌'; title.textContent = '¡Gracias por responder!'; detail.textContent = '';
    } else if (m.correct === true) {
      icon.textContent = '✔'; icon.classList.add('ok'); title.textContent = '¡Correcto!';
      detail.textContent = 'Respuesta ' + m.correctLabel + ': ' + m.correctText;
    } else if (m.correct === false) {
      icon.textContent = '✖'; icon.classList.add('bad'); title.textContent = 'Esta vez no';
      detail.textContent = 'La correcta era la ' + m.correctLabel + ': ' + m.correctText;
    } else {
      icon.textContent = 'ℹ'; title.textContent = 'No respondiste esta pregunta';
      detail.textContent = m.correctLabel ? 'La correcta era la ' + m.correctLabel + ': ' + m.correctText : '';
    }
    $('r-explanation').textContent = m.explanation || '';
    show('result');
  }

  $('join-form').addEventListener('submit', function (e) {
    e.preventDefault();
    $('join-error').textContent = '';
    var pin = /** @type {HTMLInputElement} */ ($('pin')).value.trim();
    var name = /** @type {HTMLInputElement} */ ($('name')).value.trim();
    if (!/^\d{4}$/.test(pin)) { $('join-error').textContent = 'El código tiene 4 números.'; return; }
    if (!name) { $('join-error').textContent = 'Escribe tu nombre o un apodo.'; return; }
    pending = { pin: pin, name: name };
    if (ws && ws.readyState === 1) send({ t: 'join', pin: pin, name: name, token: null });
  });

  setInterval(function () { send({ t: 'ping' }); }, 25000);
  connect();
})();
