<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  ArrowLeft,
  Check,
  ChevronLeft,
  ChevronRight,
  Coffee,
  ExternalLink,
  Eye,
  EyeOff,
  Globe,
  Lock,
  Minus,
  Monitor,
  MonitorUp,
  MonitorX,
  Pause,
  Play,
  Plus,
  QrCode,
  Rewind,
  FastForward,
  Send,
  Smartphone,
  TriangleAlert,
  UserX,
} from 'lucide-vue-next'
import AudienceStage from '@shared/components/AudienceStage.vue'
import type { VideoStatus } from '@shared/types'
import { platform } from '@shared/platform'
import { formatDuration, optionLabel } from '@shared/format'
import { articleName } from '@shared/lawFormat'
import { computePace, formatClock, formatMinutes, paceLabel } from '@shared/time'
import { api } from '@/services/api'
import { monitorLabel, useMonitors } from '@/composables/useMonitors'
import { useUi } from '@/stores/ui'
import { useClassroom } from '@/stores/classroom'
import Modal from '@/components/Modal.vue'
import BrowserControls from '@/components/BrowserControls.vue'
import BrowserMirror from '@/components/BrowserMirror.vue'
import { browserTexts } from '@/lib/linkTexts'

const router = useRouter()
const ui = useUi()
const cr = useClassroom()

const confirmEnd = ref(false)
const pauseDialog = ref(false)
const pauseMinutes = ref(10)
const timerSeconds = ref(0)
const { monitors, refresh: refreshMonitors } = useMonitors()
const projectorDialog = ref(false)
const warned = ref<string | null>(null)

const view = computed(() => cr.view)
const s = computed(() => cr.session)
const item = computed(() => cr.currentItem)
const block = computed(() => cr.currentBlock)
const stop = computed(() => cr.currentStop)
const live = computed(() => cr.live)
const projectorOpen = computed(() => !!view.value?.projector.open)

const pace = computed(() => {
  const ss = s.value
  if (!ss) return null
  // El reloj empieza cuando se muestra el primer contenido (no al abrir la clase).
  const started = ss.blockStartedAt.filter((t): t is number => t !== null)
  return computePace({
    startedAt: started.length ? Math.min(...started) : cr.now,
    now: cr.now,
    targetMinutes: ss.class.targetMinutes,
    plannedMinutes: ss.plannedMinutes,
    currentBlock: stop.value?.block ?? 0,
    showing: ss.showing,
  })
})

watch(
  () => pace.value?.warning,
  (w) => {
    if (w && w !== warned.value) {
      warned.value = w
      ui.toast(w, 'info', undefined, 9000)
    }
  },
)

const plannedStart = computed(() => {
  const out: number[] = []
  let acc = 0
  for (const m of s.value?.plannedMinutes ?? []) {
    out.push(acc)
    acc += m
  }
  return out
})

const nextStopLabel = computed(() => {
  const ss = s.value
  if (!ss) return null
  const n = ss.stops[ss.stopIndex + 1]
  if (!n) return 'Fin de la clase'
  const b = ss.class.blocks[n.block]
  const it = n.item !== null ? b.items[n.item] : null
  const t = it?.resource?.title ?? it?.question?.text ?? it?.article?.title ?? b.title
  return n.block !== stop.value?.block ? `${b.title}: ${t}` : t
})

const isQuestion = computed(() => !!item.value?.question)
const activity = computed(() => {
  const a = live.value?.activity
  return a && item.value?.question && a.questionId === item.value.question.id ? a : null
})
const pending = computed(() => (live.value?.participants ?? []).filter((p) => p.answer === null))
const isBreak = computed(() => block.value?.kind === 'break' && stop.value?.item === null)
const videoStatus = computed(() => view.value?.videoStatus ?? null)

function stopIndexOf(b: number, i: number | null): number {
  return s.value?.stops.findIndex((x) => x.block === b && x.item === i) ?? -1
}

const run = (fn: () => Promise<unknown>) => ui.attempt(fn)

/** Si el punto actual es un enlace: qué es y cómo se abre ahora (lo decide el núcleo). */
const link = computed(() => s.value?.currentLink ?? null)
/** Enlace de video (YouTube, Vimeo o archivo): se proyecta dentro de la app y se controla como un video. */
const onlineVideo = computed(() => link.value?.target === 'embed')
/** Página web o video de otra plataforma: se ve en el navegador de la clase. */
const inBrowser = computed(() => link.value?.target === 'page' || link.value?.target === 'browser_video')
/** Página abierta en el navegador de la clase (del punto actual o de la navegación libre). */
const browser = computed(() => view.value?.browser ?? null)
/** Hay navegador de la clase (si no, los enlaces se abren fuera, como siempre). */
const browserOn = computed(() => !!view.value?.browserCaps)
/** Navegación libre: el profesor pulsó «Navegador». */
const adhoc = computed(() => s.value?.mode === 'browser')
/** La página se está proyectando: el recuadro muestra su foto (o su tarjeta), no la tarjeta de espera. */
const projecting = computed(() => browser.value?.place === 'projected')
/**
 * La página está abierta solo para el profesor, en una ventana encima de Mi pantalla que puede
 * tapar los controles: «Mostrar a los alumnos» se repite en la barra inferior, que queda a la vista.
 */
const privatePage = computed(() => !!browser.value && !browser.value.error && !browser.value.shown && browser.value.place === 'private')
/** ¿Hay un video que la barra espaciadora pueda reproducir o pausar? */
const canToggleVideo = computed(() => {
  if (adhoc.value) return !!browser.value?.video
  return item.value?.resource?.kind === 'video' || onlineVideo.value || link.value?.target === 'browser_video' || (inBrowser.value && !!browser.value?.video)
})

// Lo que una página quiso hacer y no se le permitió (descargar un archivo…): se dice una sola vez.
watch(
  () => browser.value?.blockedRev ?? 0,
  (rev, before) => {
    const msg = browser.value?.blockedMessage
    if (rev > before && msg) ui.toast(msg, 'info', undefined, 8000)
  },
)

/**
 * YouTube o Vimeo que no se deja ver incrustado: se abre su página en el navegador de la clase,
 * solo el video, y se reproduce. Vale para esta clase; lo guardado en el enlace no cambia.
 */
const openAsPage = () => run(() => api.classroom.linkMode('video', false, true))

function onKey(e: KeyboardEvent) {
  const el = e.target as HTMLElement | null
  if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)) return
  if (!s.value) return
  switch (e.key) {
    case 'ArrowRight':
    case 'PageDown':
      e.preventDefault()
      run(() => api.classroom.next())
      break
    case 'ArrowLeft':
    case 'PageUp':
      e.preventDefault()
      run(() => api.classroom.prev())
      break
    case 'b':
    case 'B':
    case '.':
      e.preventDefault()
      run(() => api.classroom.blank())
      break
    case 'ArrowUp':
    case 'ArrowDown':
      // Con una página web abierta, las flechas la suben y la bajan.
      if (browser.value && !browser.value.error) {
        e.preventDefault()
        run(() => api.browser.command('scroll', { value: e.key === 'ArrowDown' ? 0.85 : -0.85 }))
      }
      break
    case ' ':
      if (canToggleVideo.value) {
        e.preventDefault()
        run(() => api.classroom.video('toggle'))
      }
      break
    case 'Escape':
      // Nunca cierra la clase por accidente.
      e.preventDefault()
      break
  }
}

onMounted(async () => {
  window.addEventListener('keydown', onKey)
})
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))

async function openProjector(id?: string) {
  projectorDialog.value = false
  await run(() => api.projection.open(id))
}

async function chooseProjector() {
  await refreshMonitors()
  projectorDialog.value = true
}

async function endClass() {
  const sid = s.value?.sessionId
  confirmEnd.value = false
  if ((await run(() => api.classroom.end())) === undefined) return
  ui.toast('Clase terminada. Los resultados quedaron guardados.', 'ok')
  router.push(sid ? `/dictadas?id=${sid}` : '/')
}

function onVideoStatus(st: VideoStatus) {
  // Sin proyector (ensayo), la copia de Mi pantalla es la que suena e informa.
  if (!projectorOpen.value) api.classroom.videoStatus(st).catch(() => {})
}

async function startLive() {
  await run(() => api.live.start(false))
}

const seekBar = computed(() => {
  const vs = videoStatus.value
  if (!vs || !vs.durationS) return 0
  return Math.min(100, (vs.positionS / vs.durationS) * 100)
})
</script>

<template>
  <div v-if="s && view" class="classroom" data-testid="classroom">
    <!-- Barra superior -->
    <header class="cr-top">
      <RouterLink to="/" class="btn btn-ghost btn-sm" title="La clase sigue en curso"><ArrowLeft :size="18" /> Inicio</RouterLink>
      <div class="col" style="gap: 0; min-width: 0">
        <strong class="ellipsis" style="font-size: 18px">{{ s.class.title }}</strong>
        <span class="subtle">{{ s.groupLabel || 'Sin grupo' }}<span v-if="s.rehearsal" class="badge badge-blue" style="margin-left: 6px">Ensayo</span></span>
      </div>
      <span class="spacer" />
      <div class="cr-clock" data-testid="clock">
        <span class="mono">{{ formatClock(pace?.elapsedMs ?? 0) }}</span>
        <span class="subtle">de {{ formatMinutes(s.class.targetMinutes) }}</span>
      </div>
      <span
        v-if="pace"
        class="badge"
        :class="{ 'badge-ok': pace.status === 'on_time', 'badge-warn': pace.status === 'late', 'badge-blue': pace.status === 'early' }"
        data-testid="pace"
        >{{ paceLabel(pace) }}</span
      >
      <button v-if="projectorOpen" class="btn btn-sm" data-testid="projector-chip" @click="run(() => api.projection.close())">
        <Monitor :size="16" color="var(--ok)" /> {{ view.projector.monitorName }} · Cerrar
      </button>
      <button v-else class="btn btn-sm btn-primary" data-testid="open-projector" @click="chooseProjector"><Monitor :size="16" /> Proyectar</button>
      <button class="btn btn-danger" data-testid="end-class" @click="confirmEnd = true">Terminar clase</button>
    </header>

    <div v-if="view.projector.disconnected && !projectorOpen" class="notice notice-danger" style="margin: 10px 16px 0">
      <MonitorX :size="20" class="icon" />
      <span class="spacer"><strong>Se desconectó el proyector.</strong> La clase sigue aquí sin problemas.</span>
      <button class="btn btn-sm" @click="chooseProjector">Volver a proyectar</button>
    </div>
    <div v-if="pace?.warning" class="notice notice-warn" style="margin: 10px 16px 0" data-testid="time-warning">
      <TriangleAlert :size="20" class="icon" /> <span>{{ pace.warning }}</span>
    </div>

    <div class="cr-body">
      <!-- Plan -->
      <nav class="cr-plan" aria-label="Plan de la clase">
        <h3 class="subtle" style="text-transform: uppercase; letter-spacing: 0.05em">Plan</h3>
        <div v-for="(b, bi) in s.class.blocks" :key="b.id" class="cr-block" :class="{ 'is-current': stop?.block === bi }">
          <div class="row" style="gap: 6px">
            <Check v-if="s.blockStartedAt[bi] && (stop?.block ?? 0) > bi" :size="16" color="var(--ok)" />
            <span class="timebar-seg" :class="`k-${b.kind}`" style="width: 4px; height: 18px; border-radius: 3px" />
            <button class="cr-link spacer ellipsis" @click="run(() => api.classroom.goto(stopIndexOf(bi, b.items.length ? 0 : null)))">
              <strong>{{ b.title }}</strong>
            </button>
            <span class="subtle mono">{{ formatClock(plannedStart[bi] * 60000) }}</span>
          </div>
          <div class="row subtle" style="gap: 4px; margin-left: 16px">
            <button class="btn btn-ghost btn-icon btn-sm" style="width: 26px; min-height: 26px" aria-label="Menos minutos" @click="run(() => api.classroom.setMinutes(bi, s!.plannedMinutes[bi] - 5))">
              <Minus :size="14" />
            </button>
            {{ s.plannedMinutes[bi] }} min
            <button class="btn btn-ghost btn-icon btn-sm" style="width: 26px; min-height: 26px" aria-label="Más minutos" @click="run(() => api.classroom.setMinutes(bi, s!.plannedMinutes[bi] + 5))">
              <Plus :size="14" />
            </button>
          </div>
          <button
            v-for="(it, ii) in b.items"
            :key="it.id"
            class="cr-item"
            :class="{ 'is-current': stop?.block === bi && stop?.item === ii }"
            :data-testid="`plan-item-${bi}-${ii}`"
            @click="run(() => api.classroom.goto(stopIndexOf(bi, ii)))"
          >
            {{ it.resource?.title ?? it.question?.text ?? (it.article ? articleName(it.article) : '') }}
          </button>
        </div>
      </nav>

      <!-- Centro: lo que ven los alumnos -->
      <section class="cr-center">
        <div class="row">
          <h3 class="subtle" style="text-transform: uppercase; letter-spacing: 0.05em">Lo que ven los alumnos</h3>
          <span v-if="view.blank" class="badge badge-danger" data-testid="hidden-badge"><EyeOff :size="14" /> Oculto</span>
          <span v-else-if="!s.showing" class="badge badge-warn">En espera</span>
          <span v-else class="badge badge-ok"><Eye :size="14" /> Mostrando</span>
          <span v-if="!projectorOpen" class="badge">Sin proyector</span>
        </div>
        <div class="cr-mirror" :class="{ 'is-hidden': view.blank }" data-testid="mirror">
          <BrowserMirror v-if="browser && projecting" :browser="browser" :preview="!!view.browserCaps?.preview" />
          <AudienceStage v-else :view="view.audience" :muted="projectorOpen" :report-video="!projectorOpen" @video-status="onVideoStatus" />
        </div>

        <!-- Controles según el contenido -->
        <div class="card cr-controls">
          <!-- Navegación libre: la página no es de ningún punto de la clase -->
          <BrowserControls v-if="adhoc" key="adhoc" adhoc :browser="browser" :link="null" :url="null" :blank="view.blank" :projector-open="projectorOpen" />

          <template v-else-if="!s.showing">
            <p class="muted spacer">El proyector está en la pantalla de espera. Nada se muestra hasta que usted lo decida.</p>
            <button class="btn btn-primary btn-xl" data-testid="show-first" @click="run(() => api.classroom.show())"><Play :size="22" /> Mostrar</button>
          </template>

          <template v-else-if="view.audience.stage.type === 'countdown' || isBreak">
            <Coffee :size="24" />
            <span class="spacer">Pausa: el proyector muestra la cuenta regresiva.</span>
            <button class="btn" @click="run(() => api.classroom.countdown(5, 'Volvemos en'))">5 min</button>
            <button class="btn" @click="run(() => api.classroom.countdown(10, 'Volvemos en'))">10 min</button>
            <button class="btn btn-primary" @click="run(() => api.classroom.countdownStop())">Terminar pausa</button>
          </template>

          <template v-else-if="view.audience.stage.type === 'join'">
            <QrCode :size="24" />
            <span class="spacer">El proyector muestra el código QR para unirse.</span>
            <button class="btn btn-primary" @click="run(() => api.classroom.countdownStop())">Volver al contenido</button>
          </template>

          <template v-else-if="item?.resource?.kind === 'pdf' || item?.resource?.kind === 'slides'">
            <button class="btn btn-lg" aria-label="Página anterior" :disabled="s.page <= (s.pageFrom ?? 1)" @click="run(() => api.classroom.setPage(s!.page - 1))">
              <ChevronLeft :size="22" />
            </button>
            <strong class="spacer" style="text-align: center; font-size: 18px" data-testid="page-label">
              Diapositiva {{ s.page }}<span v-if="s.pageTo"> de {{ s.pageTo }}</span>
            </strong>
            <button class="btn btn-lg" aria-label="Página siguiente" :disabled="!!s.pageTo && s.page >= s.pageTo" @click="run(() => api.classroom.setPage(s!.page + 1))">
              <ChevronRight :size="22" />
            </button>
          </template>

          <!-- Artículo o sección larga: su texto va repartido en varias pantallas -->
          <template v-else-if="item?.article && s.pageTo && s.pageTo > 1">
            <button class="btn btn-lg" aria-label="Pantalla anterior del texto" :disabled="s.page <= 1" @click="run(() => api.classroom.setPage(s!.page - 1))">
              <ChevronLeft :size="22" />
            </button>
            <strong class="spacer" style="text-align: center; font-size: 18px" data-testid="page-label">Texto: pantalla {{ s.page }} de {{ s.pageTo }}</strong>
            <button class="btn btn-lg" aria-label="Pantalla siguiente del texto" :disabled="s.page >= s.pageTo" @click="run(() => api.classroom.setPage(s!.page + 1))">
              <ChevronRight :size="22" />
            </button>
          </template>

          <template v-else-if="item?.resource?.kind === 'video' || onlineVideo">
            <button class="btn btn-lg" aria-label="Retroceder 10 segundos" @click="run(() => api.classroom.video('seek_by', -10))"><Rewind :size="20" /></button>
            <button class="btn btn-primary btn-lg" data-testid="video-toggle" @click="run(() => api.classroom.video('toggle'))">
              <component :is="s.video.playing ? Pause : Play" :size="22" /> {{ s.video.playing ? 'Pausar' : 'Reproducir' }}
            </button>
            <button class="btn btn-lg" aria-label="Avanzar 10 segundos" @click="run(() => api.classroom.video('seek_by', 10))"><FastForward :size="20" /></button>
            <div class="spacer col" style="gap: 4px">
              <div class="timebar-track" style="height: 10px"><div class="k-content" :style="{ width: `${seekBar}%` }" /></div>
              <span class="subtle mono">{{ formatDuration(videoStatus?.positionS ?? 0) }} / {{ formatDuration(videoStatus?.durationS ?? item?.resource?.durationS ?? null) }}</span>
            </div>
            <label class="row small">Volumen
              <input type="range" min="0" max="1" step="0.1" :value="s.video.volume" @change="run(() => api.classroom.video('volume', Number(($event.target as HTMLInputElement).value)))" />
            </label>
            <button
              v-if="onlineVideo && browserOn"
              class="btn btn-ghost btn-sm"
              title="Necesita Internet. Si el video no se ve aquí, ábralo como página: se verá en la pantalla de alumnos."
              data-testid="open-as-page"
              @click="openAsPage"
            >
              <Globe :size="16" /> {{ browserTexts.openAsPage }}
            </button>
            <button v-else-if="onlineVideo" class="btn btn-ghost btn-sm" title="Necesita Internet. Si no se ve, ábralo en el navegador." @click="run(() => platform.openExternal(item!.resource!.url!))">
              <ExternalLink :size="16" /> Navegador
            </button>
          </template>

          <!-- Página web o video de otra plataforma: en el navegador de la clase -->
          <BrowserControls
            v-else-if="inBrowser"
            :key="`punto-${s.stopIndex}`"
            :browser="browser"
            :link="link"
            :url="item?.resource?.url ?? null"
            :blank="view.blank"
            :projector-open="projectorOpen"
          />

          <template v-else-if="item?.resource?.kind === 'link'">
            <ExternalLink :size="22" />
            <span class="spacer">Contenido en línea (necesita Internet). Ábralo en el navegador y muéstrelo desde allí.</span>
            <button class="btn btn-primary" @click="run(() => platform.openExternal(item!.resource!.url!))">Abrir en el navegador</button>
          </template>

          <template v-else-if="isQuestion">
            <div class="col spacer" style="gap: 10px">
              <div class="row">
                <template v-if="live && !activity">
                  <select v-model.number="timerSeconds" class="select" style="width: auto" aria-label="Tiempo para responder">
                    <option :value="0">Sin límite de tiempo</option>
                    <option :value="20">20 segundos</option>
                    <option :value="30">30 segundos</option>
                    <option :value="60">1 minuto</option>
                  </select>
                  <button class="btn btn-primary btn-lg" data-testid="launch" @click="run(() => api.live.launch(timerSeconds || undefined))">
                    <Send :size="20" /> Enviar a los celulares
                  </button>
                </template>
                <template v-if="activity">
                  <button class="btn btn-lg" :disabled="activity.phase !== 'asking'" data-testid="close-answers" @click="run(() => api.classroom.question('close'))">
                    <Lock :size="18" /> Cerrar respuestas
                  </button>
                  <button class="btn btn-lg" :disabled="activity.phase === 'results' || activity.phase === 'revealed'" data-testid="show-results" @click="run(() => api.classroom.question('results'))">
                    Mostrar resultados
                  </button>
                </template>
                <span class="spacer" />
                <button
                  v-if="item?.question?.kind !== 'poll'"
                  class="btn btn-primary btn-lg"
                  :disabled="view.audience.stage.type === 'question' && view.audience.stage.phase === 'revealed'"
                  data-testid="reveal"
                  @click="run(() => api.classroom.question('reveal'))"
                >
                  <Eye :size="20" /> Revelar respuesta
                </button>
                <button v-if="!activity && view.audience.stage.type === 'question' && view.audience.stage.phase === 'revealed'" class="btn" @click="run(() => api.classroom.question('show'))">
                  Ocultar respuesta
                </button>
              </div>
              <!-- Solo para el profesor: respuesta correcta y reparto con nombres -->
              <div class="cr-private-q">
                <div v-for="(o, i) in item!.question!.options" :key="o.id" class="row small" style="gap: 8px">
                  <strong>{{ optionLabel(i) }})</strong>
                  <span class="spacer">{{ o.text }}</span>
                  <span v-if="o.isCorrect" class="badge badge-ok">Correcta</span>
                  <span v-if="activity" class="badge">{{ activity.counts[i] }}</span>
                </div>
                <p v-if="activity" class="subtle" data-testid="answered-count">
                  Respondieron {{ activity.answered }} de {{ live?.participants.length ?? 0 }}<span v-if="pending.length && activity.phase === 'asking'">
                    · Faltan: {{ pending.map((p) => p.name).join(', ') }}</span
                  >
                </p>
                <p v-if="!live" class="subtle">Active «Preguntas con celular» para que los alumnos respondan desde su teléfono.</p>
              </div>
            </div>
          </template>

          <template v-else>
            <span class="muted spacer">{{ block?.title }}</span>
          </template>
        </div>
        <p class="subtle">A continuación: <strong>{{ nextStopLabel }}</strong></p>
      </section>

      <!-- Derecha: notas y celulares -->
      <aside class="cr-side">
        <div class="card col">
          <h3>Mis notas</h3>
          <div v-if="s.slideNotes" class="small" style="background: var(--info-bg); border-radius: 8px; padding: 10px 12px" data-testid="slide-notes-private">
            <strong>En esta diapositiva</strong>
            <p style="white-space: pre-wrap; margin-top: 4px">{{ s.slideNotes }}</p>
          </div>
          <p v-if="block?.notes" class="small" style="white-space: pre-wrap" data-testid="private-notes">{{ block.notes }}</p>
          <p v-if="s.class.notes" class="small muted" style="white-space: pre-wrap">{{ s.class.notes }}</p>
          <p v-if="!block?.notes && !s.class.notes && !s.slideNotes" class="subtle">Sin notas para esta parte.</p>
        </div>

        <div class="card col" data-testid="live-panel">
          <div class="row"><Smartphone :size="20" /><h3 class="spacer">Preguntas con celular</h3></div>
          <template v-if="!live">
            <p class="small muted">Los alumnos responden desde el navegador de su celular, conectados al mismo WiFi. No necesitan Internet ni instalar nada.</p>
            <button class="btn btn-primary" data-testid="start-live" @click="startLive">Activar</button>
          </template>
          <template v-else>
            <div v-if="live.noNetwork" class="notice notice-warn small">
              <TriangleAlert :size="18" class="icon" />
              <span>Este equipo no está conectado a ninguna red WiFi. Conéctelo al WiFi del aula para que los celulares puedan unirse.</span>
            </div>
            <div class="row" style="align-items: flex-start">
              <div class="qr-mini" v-html="live.qrSvg" />
              <div class="col" style="gap: 2px">
                <span class="subtle">Código</span>
                <strong style="font-size: 28px; letter-spacing: 0.1em" data-testid="live-pin">{{ live.pin }}</strong>
                <span class="small mono">{{ live.url.replace('http://', '') }}</span>
                <span class="badge badge-ok">{{ live.connected }} conectados</span>
              </div>
            </div>
            <button class="btn btn-sm" @click="run(() => api.classroom.showJoin())"><QrCode :size="16" /> Mostrar código en el proyector</button>
            <div class="list" style="max-height: 180px; overflow: auto">
              <div v-for="p in live.participants" :key="p.id" class="list-item small" style="padding: 6px 2px">
                <span :style="{ color: p.connected ? 'var(--ok)' : 'var(--subtle)' }">●</span>
                <span class="spacer">{{ p.name }}</span>
                <span v-if="activity && p.answer !== null" class="badge">{{ optionLabel(p.answer) }}</span>
                <button class="btn btn-ghost btn-icon btn-sm" :aria-label="`Quitar a ${p.name}`" @click="run(() => api.live.remove(p.id))"><UserX :size="14" /></button>
              </div>
            </div>
            <button class="btn btn-sm btn-danger" @click="run(() => api.live.stop())">Desactivar</button>
          </template>
        </div>
      </aside>
    </div>

    <!-- Barra inferior -->
    <footer class="cr-bottom">
      <button class="btn btn-xl" :class="view.blank ? 'btn-danger' : ''" data-testid="blank" @click="run(() => api.classroom.blank())">
        <EyeOff :size="22" /> {{ view.blank ? 'Pantalla oculta · Mostrar' : 'Ocultar pantalla' }} <span class="kbd">B</span>
      </button>
      <button class="btn btn-xl" @click="pauseDialog = true"><Coffee :size="22" /> Pausa</button>
      <button
        v-if="browserOn"
        class="btn btn-xl"
        :disabled="adhoc"
        title="Abra una página web o haga una búsqueda. Los alumnos la ven cuando usted lo decida."
        data-testid="browser-adhoc"
        @click="run(() => api.browser.adhoc())"
      >
        <Globe :size="22" /> Navegador
      </button>
      <button
        v-if="privatePage"
        class="btn btn-primary btn-xl"
        title="La página está abierta solo en su pantalla. Pulse aquí para que la vean los alumnos."
        data-testid="browser-show-footer"
        @click="run(() => api.browser.place('students'))"
      >
        <MonitorUp :size="22" /> {{ browserTexts.show }}
      </button>
      <span class="spacer" />
      <button class="btn btn-xl" data-testid="prev" @click="run(() => api.classroom.prev())"><ChevronLeft :size="24" /> Anterior</button>
      <button class="btn btn-primary btn-xl" data-testid="next" @click="run(() => api.classroom.next())">Siguiente <ChevronRight :size="24" /></button>
    </footer>

    <Modal v-if="confirmEnd" title="¿Terminar la clase?" @close="confirmEnd = false">
      <p>Se guardarán los resultados, se desactivarán las preguntas con celular y el proyector volverá a la pantalla de espera.</p>
      <template #footer>
        <button class="btn" @click="confirmEnd = false">Seguir con la clase</button>
        <button class="btn btn-primary btn-lg" data-testid="confirm-end" @click="endClass">Terminar clase</button>
      </template>
    </Modal>
    <Modal v-if="pauseDialog" title="Pausa" @close="pauseDialog = false">
      <p>El proyector mostrará una cuenta regresiva: «Volvemos en…».</p>
      <div class="chips">
        <button v-for="m in [5, 10, 15, 20]" :key="m" class="chip" :aria-pressed="pauseMinutes === m" @click="pauseMinutes = m">{{ m }} min</button>
      </div>
      <template #footer>
        <button class="btn" @click="pauseDialog = false">Cancelar</button>
        <button class="btn btn-primary" @click="pauseDialog = false; run(() => api.classroom.countdown(pauseMinutes, 'Volvemos en'))">Empezar pausa</button>
      </template>
    </Modal>
    <Modal v-if="projectorDialog" title="¿En qué pantalla proyectar?" @close="projectorDialog = false">
      <button v-for="m in monitors.filter((x) => !x.isMainWindow)" :key="m.id" class="btn btn-lg btn-block" @click="openProjector(m.id)">
        <Monitor :size="20" /> {{ monitorLabel(m) }}
      </button>
      <div v-if="!monitors.some((x) => !x.isMainWindow)" class="notice notice-warn">
        <TriangleAlert :size="20" class="icon" />
        <span>Solo se detecta una pantalla. Conecte el proyector y pulse <span class="kbd">Windows</span> + <span class="kbd">P</span> → «Extender».</span>
      </div>
      <p class="hint">Si comparte por Teams o Zoom, comparta solo la ventana «Aula Digital · Pantalla de alumnos», no el escritorio completo.</p>
    </Modal>
  </div>
  <div v-else class="page">
    <div class="card empty">
      <h3>No hay ninguna clase en curso</h3>
      <p>Elija una clase y pulse «Iniciar clase».</p>
      <RouterLink to="/clases" class="btn btn-primary btn-lg">Ir a Mis clases</RouterLink>
    </div>
  </div>
</template>

<style scoped>
.classroom {
  height: 100%;
  display: grid;
  grid-template-rows: auto auto auto 1fr auto;
  background: var(--bg);
}
.cr-top {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 10px 16px;
  background: var(--surface);
  border-bottom: 1px solid var(--border);
}
.cr-clock {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.cr-clock .mono {
  font-size: 26px;
  font-weight: 700;
}
.cr-body {
  /* Siempre en la fila que se estira (haya o no avisos encima): la barra inferior
     queda pegada abajo aunque el plan y el contenido sean cortos. */
  grid-row: 4;
  display: grid;
  grid-template-columns: 270px minmax(0, 1fr) 300px;
  gap: 16px;
  padding: 14px 16px;
  min-height: 0;
}
.cr-plan {
  overflow-x: hidden;
  overflow-y: auto;
  display: grid;
  gap: 8px;
  align-content: start;
}
.cr-block {
  min-width: 0;
  padding: 8px;
  border-radius: 10px;
  border: 1px solid transparent;
}
.cr-block.is-current {
  background: var(--surface);
  border-color: var(--border);
}
.cr-link {
  min-width: 0;
  border: 0;
  background: none;
  text-align: left;
  color: var(--text);
  font: inherit;
  cursor: pointer;
  padding: 0;
}
.cr-item {
  display: block;
  width: calc(100% - 16px);
  margin: 2px 0 0 16px;
  text-align: left;
  border: 0;
  background: none;
  border-radius: 8px;
  padding: 6px 8px;
  font: inherit;
  font-size: 14px;
  color: var(--muted);
  cursor: pointer;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.cr-item:hover {
  background: var(--surface-2);
}
.cr-item.is-current {
  background: var(--blue);
  color: #fff;
  font-weight: 650;
}
.cr-center {
  /* En columna: si los controles necesitan más espacio (una página web o un video en
     línea tienen varias filas), el recuadro se encoge; si aun así no caben, esta
     columna se desplaza. Nunca queda un botón escondido debajo de la barra inferior. */
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
}
.cr-center > * {
  flex: 0 0 auto;
}
.cr-center > .cr-mirror {
  flex: 0 1 auto;
  min-height: 190px;
}
.cr-mirror {
  aspect-ratio: 16 / 9;
  border-radius: 12px;
  overflow: hidden;
  border: 3px solid #0b1220;
  box-shadow: var(--shadow);
  max-height: calc(100vh - 360px);
  margin: 0 auto;
  width: 100%;
}
.cr-mirror.is-hidden {
  border-color: var(--danger);
}
.cr-controls {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.cr-private-q {
  display: grid;
  gap: 4px;
  background: var(--surface-2);
  border-radius: 10px;
  padding: 10px 12px;
}
.cr-side {
  display: grid;
  gap: 14px;
  align-content: start;
  overflow: auto;
}
.qr-mini {
  width: 120px;
  height: 120px;
  background: #fff;
  border-radius: 8px;
  padding: 4px;
  flex: 0 0 auto;
}
.qr-mini :deep(svg) {
  width: 100%;
  height: 100%;
}
.cr-bottom {
  grid-row: 5;
  display: flex;
  /* En una ventana angosta, con un botón más («Mostrar a los alumnos»), pasan a dos renglones. */
  flex-wrap: wrap;
  gap: 12px;
  align-items: center;
  padding: 12px 16px;
  background: var(--surface);
  border-top: 1px solid var(--border);
}
</style>
