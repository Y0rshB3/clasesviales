<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { Archive, CircleCheck, Copy, Download, ExternalLink, FileInput, Globe, KeyRound, Monitor, Moon, Pencil, RefreshCw, ShieldCheck, Smartphone, Sparkles, Sun, Trash2, Upload, Wifi } from 'lucide-vue-next'
import type { AiStatus, AppInfo, BackupManifest, ConverterStatus, MonitorInfo, TrashItem } from '@shared/types'
import { formatDateTime } from '@shared/format'
import { platform } from '@shared/platform'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useClassroom } from '@/stores/classroom'
import { fileFilters } from '@/texts/es'
import Modal from '@/components/Modal.vue'
import { recommendedModel } from '@/lib/aiModels'
import { useMonitors } from '@/composables/useMonitors'

const route = useRoute()
const ui = useUi()
const cr = useClassroom()
const s = computed(() => ui.settings)
// Pantallas: la lista se actualiza sola al conectar el proyector o arrastrar Mi pantalla a otra.
const { monitors, target: projectorTarget } = useMonitors()
const naming = ref<{ monitor: MonitorInfo; name: string } | null>(null)
const nameIdeas = ['Proyector del aula', 'Mi portátil', 'Televisor', 'Monitor grande']
const info = ref<AppInfo | null>(null)
const trash = ref<TrashItem[]>([])
const aiStatus = ref<AiStatus | null>(null)
const converter = ref<ConverterStatus | null>(null)
const geminiKey = ref('')
// Guías para conseguir la IA gratis (se abren en el navegador).
const GEMINI_KEYS_URL = 'https://aistudio.google.com/app/apikey'
const OLLAMA_URL = 'https://ollama.com/download'
const OLLAMA_COMMAND = 'ollama pull llama3.2:3b'
const showKeyHelp = ref(false)
function openLink(url: string) {
  platform.openExternal(url).catch((e) => ui.error(e))
}
async function copyCommand() {
  try {
    await navigator.clipboard.writeText(OLLAMA_COMMAND)
    ui.toast('Comando copiado. Péguelo en el Símbolo del sistema y pulse Enter.', 'ok')
  } catch {
    ui.toast(`Escriba este comando: ${OLLAMA_COMMAND}`, 'info', undefined, 9000)
  }
}
const testing = ref(false)
const restoreCandidate = ref<{ path: string; manifest: BackupManifest } | null>(null)
const confirmEmpty = ref(false)
const busy = ref(false)

// Campos de texto con copia local: lo que el profesor escribe no se pierde si la
// pantalla se actualiza antes de guardar (solo se sincronizan si cambia lo guardado).
const ollamaUrl = ref('')
const wifiName = ref('')
const livePort = ref(47800)
watch(() => s.value?.ollamaUrl, (v) => (ollamaUrl.value = v ?? ''), { immediate: true })
watch(() => s.value?.liveWifiName, (v) => (wifiName.value = v ?? ''), { immediate: true })
watch(() => s.value?.livePort, (v) => (livePort.value = v ?? 47800), { immediate: true })

const entityNames: Record<string, string> = {
  modules: 'Módulo',
  classes: 'Clase',
  resources: 'Material',
  questions: 'Pregunta',
  legal_sources: 'Fuente',
  legal_articles: 'Artículo',
}

async function load() {
  info.value = (await ui.attempt(() => api.appInfo())) ?? null
  trash.value = (await ui.attempt(() => api.trash.list())) ?? []
  converter.value = (await ui.attempt(() => api.converters.status())) ?? null
  if (s.value && s.value.aiProvider !== 'none') aiStatus.value = (await ui.attempt(() => api.ai.status())) ?? null
}
onMounted(async () => {
  await load()
  if (route.hash) {
    await nextTick()
    document.getElementById(route.hash.slice(1))?.scrollIntoView({ behavior: 'smooth' })
  }
})

const update = (patch: Parameters<typeof ui.updateSettings>[0]) => ui.attempt(() => ui.updateSettings(patch))

async function setProvider(p: string) {
  await update({ aiProvider: p })
  if (p === 'none') aiStatus.value = null
  else await refreshAi()
}
async function refreshConverter() {
  converter.value = (await ui.attempt(() => api.converters.status(true))) ?? converter.value
}
/** Comprueba la IA. Si todavía no hay modelo elegido (o el guardado ya no existe), elige uno recomendado. */
async function refreshAi() {
  aiStatus.value = (await ui.attempt(() => api.ai.status())) ?? null
  const st = aiStatus.value
  const cur = ui.settings
  if (!st || !cur || !st.models.length) return
  const field = st.provider === 'gemini' ? 'geminiModel' : st.provider === 'ollama' ? 'ollamaModel' : null
  if (!field || st.models.includes(cur[field])) return
  const pick = recommendedModel(st.provider, st.models)
  if (!pick) return
  await update({ [field]: pick })
  aiStatus.value = (await ui.attempt(() => api.ai.status())) ?? null
}
async function saveKey() {
  const r = await ui.attempt(() => api.settings.setGeminiKey(geminiKey.value))
  if (r) {
    ui.settings = r
    geminiKey.value = ''
    await refreshAi()
    if (aiStatus.value?.available) ui.toast('¡Listo! Clave guardada y la IA en línea ya funciona.', 'ok', undefined, 6000)
    else ui.toast(`Clave guardada. ${aiStatus.value?.message ?? ''}`, 'info', undefined, 8000)
  }
}
async function clearKey() {
  const r = await ui.attempt(() => api.settings.clearGeminiKey())
  if (r) ui.settings = r
  await refreshAi()
}

// Prueba con el celular del profesor
async function startTest() {
  testing.value = true
  await ui.attempt(() => api.live.start(true))
}
async function stopTest() {
  testing.value = false
  await ui.attempt(() => api.live.stop())
}
const testConnected = computed(() => (cr.live?.participants.length ?? 0) > 0)

// Proyector
async function testProjector(m: MonitorInfo) {
  if ((await ui.attempt(() => api.projection.open(m.id))) === undefined) return
  // Queda como la pantalla habitual del proyector.
  const st = await ui.attempt(() => api.settings.get())
  if (st) ui.settings = st
}
/** Dónde está (o estará) la pantalla de alumnos. */
function isProjector(m: MonitorInfo) {
  const p = cr.view?.projector
  return p?.open ? p.monitorId === m.id : projectorTarget.value?.id === m.id
}
async function saveName() {
  const n = naming.value
  if (!n) return
  if (await ui.attempt(() => api.projection.rename(n.monitor.id, n.name))) {
    naming.value = null
    ui.toast(n.name.trim() ? `Listo: esta pantalla ahora se llama «${n.name.trim()}».` : 'Se quitó el nombre de la pantalla.', 'ok')
  }
}

// Copias de seguridad
async function createBackup() {
  const date = new Date().toISOString().slice(0, 10)
  const path = await platform.pickSavePath(`aula-digital-copia-${date}.zip`, fileFilters.backup)
  if (!path) return
  busy.value = true
  const m = await ui.attempt(() => api.backup.create(path))
  busy.value = false
  if (m) ui.toast(`Copia guardada: ${m.classes} clases, ${m.questions} preguntas y ${m.files} archivos.`, 'ok', undefined, 8000)
}
async function pickRestore() {
  const path = await platform.pickOpenPath(fileFilters.backup)
  if (!path) return
  const manifest = await ui.attempt(() => api.backup.inspect(path))
  if (manifest) restoreCandidate.value = { path, manifest }
}
async function doRestore() {
  const c = restoreCandidate.value
  if (!c) return
  busy.value = true
  const m = await ui.attempt(() => api.backup.restore(c.path))
  busy.value = false
  restoreCandidate.value = null
  if (m) {
    await ui.loadSettings()
    await load()
    ui.toast('Copia restaurada. Sus datos anteriores se guardaron por seguridad en la carpeta de copias automáticas.', 'ok', undefined, 9000)
  }
}

async function restoreItem(t: TrashItem) {
  await ui.attempt(() => api.trash.restore(t.entity, t.id))
  trash.value = (await ui.attempt(() => api.trash.list())) ?? []
}
async function emptyTrash() {
  confirmEmpty.value = false
  await ui.attempt(() => api.trash.empty())
  trash.value = []
}
async function deleteAnswers() {
  const n = await ui.attempt(() => api.sessions.deleteStudentAnswers())
  if (n != null) ui.toast(`Se borraron ${n} respuestas guardadas por alumno.`, 'ok')
}
/** «Borrar lo que recuerda el navegador de la clase»: cuentas abiertas y avisos aceptados en las páginas web. */
async function clearBrowserData() {
  if ((await ui.attempt(() => api.browser.clearData())) !== undefined) ui.toast('Listo: el navegador de la clase ya no recuerda cuentas ni avisos.', 'ok')
}
async function clearAiHistory() {
  if ((await ui.attempt(() => api.ai.clearHistory())) != null) ui.toast('Historial del asistente borrado.', 'ok')
}
</script>

<template>
  <div v-if="s" class="page" data-testid="settings" style="max-width: 980px">
    <h1>Ajustes</h1>

    <section class="card col">
      <h2>Apariencia</h2>
      <div class="chips">
        <button class="chip" :aria-pressed="s.theme === 'light'" @click="update({ theme: 'light' })"><Sun :size="16" /> Claro</button>
        <button class="chip" :aria-pressed="s.theme === 'dark'" data-testid="theme-dark" @click="update({ theme: 'dark' })"><Moon :size="16" /> Oscuro</button>
        <button class="chip" :aria-pressed="s.theme === 'system'" @click="update({ theme: 'system' })">Como Windows</button>
      </div>
    </section>

    <section id="proyector" class="card col">
      <div class="row"><Monitor :size="22" /><h2>Proyector</h2></div>
      <div class="list" data-testid="monitor-list">
        <div v-for="m in monitors" :key="m.id" class="list-item" :data-testid="`monitor-${m.id}`">
          <Monitor :size="20" />
          <span class="spacer col" style="gap: 2px">
            <span>
              <strong v-if="m.nickname">{{ m.nickname }}</strong>
              <span :class="{ subtle: m.nickname }">{{ m.nickname ? ` · ${m.name}` : m.name }}</span>
            </span>
            <span class="row" style="gap: 6px">
              <span v-if="m.isMainWindow" class="badge" data-testid="badge-main">Aquí está Mi pantalla</span>
              <span v-if="isProjector(m)" class="badge badge-blue" data-testid="badge-projector">
                {{ cr.view?.projector.open ? 'Aquí se ve la pantalla de alumnos' : 'Aquí se proyectará' }}
              </span>
            </span>
          </span>
          <button class="btn btn-sm btn-ghost" data-testid="monitor-rename" @click="naming = { monitor: m, name: m.nickname }">
            <Pencil :size="16" /> {{ m.nickname ? 'Cambiar nombre' : 'Ponerle nombre' }}
          </button>
          <button v-if="!m.isMainWindow" class="btn btn-sm" data-testid="monitor-test" @click="testProjector(m)">Probar aquí</button>
        </div>
      </div>
      <p class="hint" style="margin: 0">
        Si arrastra la ventana de Aula Digital a otra pantalla, esta lista se actualiza sola y la pantalla de alumnos pasa a la otra.
        «Probar aquí» muestra el nombre de la pantalla en grande, para saber cuál es cuál.
      </p>
      <button v-if="cr.view?.projector.open" class="btn" style="justify-self: start" @click="ui.attempt(() => api.projection.close())">Cerrar la pantalla de alumnos</button>
      <p class="hint">
        Use Windows en modo <strong>Extender</strong> (<span class="kbd">Windows</span> + <span class="kbd">P</span>). Si comparte por Teams o
        Zoom, comparta solo la ventana «Pantalla de alumnos». <RouterLink to="/ayuda/proyector">Ver guía</RouterLink>
      </p>
    </section>

    <section id="powerpoint" class="card col" data-testid="converter-section">
      <div class="row"><FileInput :size="22" /><h2>Presentaciones de PowerPoint</h2></div>
      <p class="small muted">
        Al agregar un archivo de PowerPoint (.pptx), Aula Digital lo convierte en PDF usando un programa instalado en este equipo. Se pierden
        las animaciones y los videos incrustados (agréguelos aparte).
      </p>
      <div class="row">
        <span class="badge" :class="converter?.available.length ? 'badge-ok' : 'badge-warn'">
          {{ converter?.available.length ? converter.available[0] : 'Sin convertidor' }}
        </span>
        <span class="small spacer">{{ converter?.message }}</span>
        <button class="btn btn-sm" @click="refreshConverter"><RefreshCw :size="16" /> Volver a buscar</button>
      </div>
    </section>

    <section id="paginas-web" class="card col" data-testid="browser-settings">
      <div class="row"><Globe :size="22" /><h2>Páginas web en clase</h2></div>
      <p class="small muted">
        Las páginas web y los videos de Facebook, TikTok, Instagram y otras plataformas se ven dentro de Aula Digital, en la pantalla de
        alumnos, y usted los maneja desde Mi pantalla. Necesitan Internet.
      </p>
      <label class="check">
        <input type="checkbox" :checked="s.browserEnabled" data-testid="browser-enabled" @change="update({ browserEnabled: ($event.target as HTMLInputElement).checked })" />
        Mostrar páginas web dentro de la aplicación
      </label>
      <p class="hint" style="margin: 0">
        Si algo no funciona bien en este equipo, apague esta opción: los enlaces volverán a abrirse en el navegador del computador, como antes.
      </p>
      <div class="row">
        <button class="btn" data-testid="browser-clear" @click="clearBrowserData">Borrar lo que recuerda el navegador de la clase</button>
        <span class="small muted spacer">Borra las cuentas abiertas y los avisos aceptados en las páginas web.</span>
      </div>
      <p class="hint" style="margin: 0">No abra sus cuentas personales en el navegador de la clase si el computador es compartido. <RouterLink to="/ayuda/paginas-web">Ver guía</RouterLink></p>
    </section>

    <section id="celulares" class="card col">
      <div class="row"><Smartphone :size="22" /><h2>Preguntas con celular</h2></div>
      <p class="small muted">Los alumnos se conectan al mismo WiFi que este equipo y responden desde el navegador. No necesitan Internet.</p>
      <div class="grid grid-2">
        <label class="field">
          <span>Nombre del WiFi del aula (se muestra a los alumnos)</span>
          <input v-model="wifiName" class="input" placeholder="Ej.: AulaVial" @change="update({ liveWifiName: wifiName })" />
        </label>
        <label class="field">
          <span>Puerto (avanzado)</span>
          <input v-model.number="livePort" class="input" type="number" min="1024" max="65535" @change="update({ livePort })" />
        </label>
      </div>
      <label class="check">
        <input type="checkbox" :checked="s.saveStudentAnswers" @change="update({ saveStudentAnswers: ($event.target as HTMLInputElement).checked })" />
        Guardar las respuestas de cada alumno (por defecto solo se guardan los porcentajes por pregunta)
      </label>
      <button class="btn btn-primary" style="justify-self: start" data-testid="test-phone" @click="startTest"><Wifi :size="18" /> Probar con mi celular</button>
    </section>

    <section id="ia" class="card col">
      <div class="row"><Sparkles :size="22" /><h2>Asistente IA (opcional)</h2></div>
      <div class="chips">
        <button class="chip" :aria-pressed="s.aiProvider === 'none'" @click="setProvider('none')">Sin IA</button>
        <button class="chip" :aria-pressed="s.aiProvider === 'ollama'" @click="setProvider('ollama')">Local (Ollama)</button>
        <button class="chip" :aria-pressed="s.aiProvider === 'gemini'" @click="setProvider('gemini')">En línea (Gemini)</button>
      </div>
      <p v-if="s.aiProvider === 'none'" class="small muted">Toda la aplicación funciona sin IA. El asistente ayuda a preparar preguntas y planes, pero usted siempre revisa todo.</p>

      <template v-if="s.aiProvider === 'ollama'">
        <p class="small muted">
          La IA local es <strong>gratis</strong> y funciona en este equipo: sus documentos no salen de él. Necesita tener instalado Ollama y al
          menos un modelo. El rendimiento depende de la memoria y el procesador del equipo. Aula Digital no descarga modelos por su cuenta.
        </p>
        <div v-if="!aiStatus?.available" class="key-help" data-testid="ollama-help">
          <strong class="row" style="gap: 8px"><Download :size="18" /> Cómo instalarla (una sola vez, unos 10 minutos)</strong>
          <ol>
            <li>Pulse <strong>Descargar Ollama</strong>. Se abre su página; descargue la versión para Windows e instálela como cualquier programa.</li>
            <li>
              Abra el <strong>Símbolo del sistema</strong> (busque «cmd» en el menú Inicio), pegue este comando y pulse Enter. Descarga un modelo pequeño
              (unos 2 GB):
              <span class="row" style="gap: 8px; margin-top: 4px">
                <code class="mono cmd">{{ OLLAMA_COMMAND }}</code>
                <button class="btn btn-sm" data-testid="ollama-copy" @click="copyCommand"><Copy :size="14" /> Copiar</button>
              </span>
            </li>
            <li>Cuando termine, vuelva aquí y pulse <strong>Probar conexión</strong>. El modelo se elige solo.</li>
          </ol>
          <button class="btn" data-testid="ollama-open" @click="openLink(OLLAMA_URL)"><ExternalLink :size="16" /> Descargar Ollama</button>
        </div>
        <label class="field">
          <span>Dirección de Ollama</span>
          <input v-model="ollamaUrl" class="input" data-testid="ollama-url" @change="update({ ollamaUrl }).then(refreshAi)" />
        </label>
        <label v-if="aiStatus?.models.length" class="field">
          <span>Modelo</span>
          <select class="select" :value="s.ollamaModel" @change="update({ ollamaModel: ($event.target as HTMLSelectElement).value }).then(refreshAi)">
            <option value="">Elija un modelo…</option>
            <option v-for="m in aiStatus.models" :key="m" :value="m">{{ m }}</option>
          </select>
        </label>
      </template>

      <template v-if="s.aiProvider === 'gemini'">
        <div class="notice notice-warn">
          <ShieldCheck :size="20" class="icon" />
          <div class="small">
            Con la IA en línea, los textos que usted envíe salen de este equipo hacia Google. La cuota gratuita y los modelos pueden cambiar,
            y Google indica que los datos del nivel gratuito pueden usarse para mejorar sus productos. No envíe datos personales de alumnos.
            Antes de cada envío, Aula Digital le mostrará qué se va a enviar.
          </div>
        </div>
        <label class="check">
          <input type="checkbox" :checked="s.remoteAiConsent" @change="update({ remoteAiConsent: ($event.target as HTMLInputElement).checked }).then(refreshAi)" />
          Entiendo el aviso y quiero usar la IA en línea
        </label>
        <div v-if="!s.geminiKeySet || showKeyHelp" class="key-help" data-testid="gemini-help">
          <strong class="row" style="gap: 8px"><KeyRound :size="18" /> Cómo conseguir su clave gratis (2 minutos)</strong>
          <ol>
            <li>Pulse <strong>Abrir Google AI Studio</strong>. Se abre en el navegador.</li>
            <li>Entre con su cuenta de Google (la misma de Gmail).</li>
            <li>
              Pulse <strong>Crear clave de API</strong> (en inglés: «Create API key»). Si le pregunta por un proyecto, acepte el que le propone.
            </li>
            <li>Copie la clave que aparece: es una línea larga de letras y números (suele empezar con «AIza»).</li>
            <li>Vuelva aquí, péguela abajo y pulse <strong>Guardar clave</strong>. Aula Digital la prueba y elige el modelo sola: si todo está bien, dice «¡Listo!».</li>
          </ol>
          <p class="small muted" style="margin: 0">
            El nivel gratuito no pide tarjeta de crédito. Si se acaba la cuota del día, la IA lo avisa y el resto de la aplicación sigue funcionando.
            No comparta su clave con nadie.
          </p>
          <button class="btn" data-testid="gemini-open" @click="openLink(GEMINI_KEYS_URL)"><ExternalLink :size="16" /> Abrir Google AI Studio</button>
        </div>
        <button v-else class="btn btn-sm btn-ghost" style="justify-self: start" @click="showKeyHelp = true">¿Cómo conseguir otra clave?</button>
        <div class="row">
          <input v-model="geminiKey" class="input spacer" type="password" autocomplete="off" :placeholder="s.geminiKeySet ? 'Clave guardada ✓ (escriba otra para cambiarla)' : 'Pegue aquí su clave de Google AI Studio'" data-testid="gemini-key" />
          <button class="btn btn-primary" :disabled="!geminiKey" @click="saveKey">Guardar clave</button>
          <button v-if="s.geminiKeySet" class="btn" @click="clearKey">Borrar clave</button>
        </div>
        <p class="hint">La clave se guarda en el Administrador de credenciales de Windows, nunca en un archivo.</p>
        <label v-if="aiStatus?.models.length" class="field">
          <span>Modelo</span>
          <select class="select" :value="s.geminiModel" @change="update({ geminiModel: ($event.target as HTMLSelectElement).value }).then(refreshAi)">
            <option value="">Elija un modelo…</option>
            <option v-for="m in aiStatus.models" :key="m" :value="m">{{ m }}</option>
          </select>
        </label>
      </template>

      <div v-if="s.aiProvider !== 'none'" class="row">
        <span class="badge" :class="aiStatus?.available ? 'badge-ok' : 'badge-warn'">{{ aiStatus?.available ? 'Listo' : 'No disponible' }}</span>
        <span class="small spacer">{{ aiStatus?.message }}</span>
        <button class="btn btn-sm" @click="refreshAi">Probar conexión</button>
      </div>
    </section>

    <section id="copias" class="card col">
      <div class="row"><Archive :size="22" /><h2>Copias de seguridad</h2></div>
      <p class="small muted">
        Guarde todo (clases, preguntas, normativa y materiales) en un solo archivo, por ejemplo en una memoria USB. Además, al cerrar la aplicación
        se guarda una copia automática de los datos (se conservan las últimas 7).
      </p>
      <div class="row">
        <button class="btn btn-primary" :disabled="busy" data-testid="create-backup" @click="createBackup"><Archive :size="18" /> Crear copia de seguridad</button>
        <button class="btn" :disabled="busy" @click="pickRestore"><Upload :size="18" /> Restaurar una copia</button>
      </div>
      <p v-if="info" class="hint mono">Copias automáticas: {{ info.backupsDir }}</p>
    </section>

    <section class="card col">
      <div class="row"><Trash2 :size="22" /><h2 class="spacer">Papelera</h2>
        <button v-if="trash.length" class="btn btn-sm btn-danger" @click="confirmEmpty = true">Vaciar papelera</button></div>
      <p class="small muted">Lo que elimina queda aquí 30 días por si necesita recuperarlo.</p>
      <div class="list">
        <div v-for="t in trash" :key="t.entity + t.id" class="list-item">
          <span class="badge">{{ entityNames[t.entity] ?? t.entity }}</span>
          <span class="spacer ellipsis">{{ t.title }}</span>
          <span class="subtle">{{ formatDateTime(t.deletedAt) }}</span>
          <button class="btn btn-sm" @click="restoreItem(t)">Recuperar</button>
        </div>
        <p v-if="!trash.length" class="subtle">La papelera está vacía.</p>
      </div>
    </section>

    <section class="card col">
      <div class="row"><ShieldCheck :size="22" /><h2>Privacidad y datos</h2></div>
      <p class="small muted">Todos los datos se guardan solo en este equipo. Aula Digital no envía información a Internet (salvo la IA en línea, si usted la activa).</p>
      <div class="row">
        <button class="btn" @click="deleteAnswers">Borrar respuestas guardadas por alumno</button>
        <button class="btn" @click="clearAiHistory">Borrar historial del asistente</button>
      </div>
      <p v-if="info" class="hint mono">Datos: {{ info.dataDir }}</p>
      <p v-if="info" class="hint">Aula Digital {{ info.version }}</p>
    </section>

    <Modal v-if="testing" title="Probar con mi celular" @close="stopTest">
      <div v-if="cr.live" class="row" style="align-items: flex-start; gap: 20px">
        <div class="qr-box" data-testid="test-qr" v-html="cr.live.qrSvg" />
        <div class="col spacer">
          <ol class="small" style="padding-left: 18px; margin: 0; line-height: 1.8" data-testid="test-steps">
            <li>Conecte su celular al mismo WiFi que este equipo.</li>
            <li>Escanee el código con la cámara del celular.</li>
            <li>O escriba en el navegador: <strong class="mono">{{ cr.live.url.replace('http://', '') }}</strong> (código {{ cr.live.pin }})</li>
          </ol>
          <div v-if="cr.live.noNetwork" class="notice notice-warn small">
            Este equipo no está conectado a ninguna red WiFi. Conéctelo al WiFi del aula y vuelva a probar.
          </div>
          <div v-if="testConnected" class="notice notice-ok" data-testid="test-ok">
            <CircleCheck :size="20" class="icon" />
            <span><strong>¡Funciona!</strong> Se conectó «{{ cr.live.participants[0].name }}». Los alumnos podrán responder en esta red.</span>
          </div>
          <div v-else class="notice">
            <span class="small">Esperando la conexión… Si después de un minuto no se conecta, la red del aula puede estar bloqueando los celulares. <RouterLink to="/ayuda/celulares">Qué hacer</RouterLink></span>
          </div>
          <label v-if="cr.live.candidates.length > 1" class="field small">
            <span>Red de este equipo (avanzado)</span>
            <select class="select" :value="cr.live.ip" @change="ui.attempt(() => api.live.setIp(($event.target as HTMLSelectElement).value))">
              <option v-for="c in cr.live.candidates" :key="c.ip" :value="c.ip">{{ c.ip }} · {{ c.interface }}</option>
            </select>
          </label>
        </div>
      </div>
      <p v-else class="muted">Activando…</p>
      <template #footer><button class="btn btn-primary" @click="stopTest">Terminar prueba</button></template>
    </Modal>

    <Modal v-if="restoreCandidate" title="¿Restaurar esta copia?" @close="restoreCandidate = null">
      <p>Copia del {{ formatDateTime(restoreCandidate.manifest.createdAt) }}:</p>
      <ul>
        <li>{{ restoreCandidate.manifest.modules }} módulos y {{ restoreCandidate.manifest.classes }} clases</li>
        <li>{{ restoreCandidate.manifest.questions }} preguntas y {{ restoreCandidate.manifest.articles }} artículos</li>
        <li>{{ restoreCandidate.manifest.resources }} materiales ({{ restoreCandidate.manifest.files }} archivos)</li>
      </ul>
      <p class="notice notice-warn small">Los datos actuales se reemplazarán. Antes se guardará una copia automática de ellos por seguridad.</p>
      <template #footer>
        <button class="btn" @click="restoreCandidate = null">Cancelar</button>
        <button class="btn btn-primary" :disabled="busy" @click="doRestore">Restaurar</button>
      </template>
    </Modal>
    <Modal v-if="confirmEmpty" title="¿Vaciar la papelera?" @close="confirmEmpty = false">
      <p>Los {{ trash.length }} elementos se eliminarán definitivamente. Esta acción no se puede deshacer.</p>
      <template #footer>
        <button class="btn" @click="confirmEmpty = false">Cancelar</button>
        <button class="btn btn-danger" @click="emptyTrash">Vaciar papelera</button>
      </template>
    </Modal>
    <Modal v-if="naming" title="Nombre de la pantalla" @close="naming = null">
      <p class="small muted" style="margin-top: 0">
        Póngale un nombre fácil de reconocer a «{{ naming.monitor.name }}». Se verá aquí, al empezar la clase y al elegir dónde proyectar.
      </p>
      <label class="field">
        <span>Nombre</span>
        <input v-model="naming.name" class="input" maxlength="40" placeholder="Ej.: Proyector del aula" data-testid="monitor-name" @keydown.enter="saveName" />
      </label>
      <div class="row" style="gap: 6px; flex-wrap: wrap">
        <button v-for="idea in nameIdeas" :key="idea" class="chip" type="button" @click="naming.name = idea">{{ idea }}</button>
      </div>
      <template #footer>
        <button v-if="naming.monitor.nickname" class="btn btn-ghost" style="margin-right: auto" @click="naming.name = ''; saveName()">Quitar el nombre</button>
        <button class="btn" @click="naming = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="monitor-name-save" @click="saveName">Guardar</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.key-help {
  display: grid;
  gap: 8px;
  justify-items: start;
  background: var(--blue-50);
  border-radius: 12px;
  padding: 14px 16px;
}
.key-help ol {
  margin: 0;
  padding-left: 22px;
  line-height: 1.7;
}
.cmd {
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 4px 10px;
}
.qr-box {
  flex: 0 0 auto;
  width: 200px;
  height: 200px;
  background: #fff;
  border-radius: 12px;
  padding: 6px;
  box-sizing: border-box;
}
.qr-box :deep(svg) {
  display: block;
  width: 100%;
  height: 100%;
}
</style>
