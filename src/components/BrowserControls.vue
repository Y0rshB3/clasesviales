<script setup lang="ts">
// Controles de Mi pantalla para una página web o un video de otra plataforma
// (Facebook, TikTok…) que se ven en el navegador de la clase, y para la navegación
// libre («Navegador»). Solo existe en Mi pantalla: los alumnos ven la página, nunca
// estos botones ni la dirección.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ExternalLink,
  Eye,
  FastForward,
  Globe,
  MonitorDown,
  MonitorUp,
  Pause,
  Play,
  RotateCw,
  Rewind,
  Shuffle,
  TriangleAlert,
  Video,
  X,
} from 'lucide-vue-next'
import type { BrowserView, LinkInfo } from '@shared/types'
import { platform } from '@shared/platform'
import { formatDuration } from '@shared/format'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { browserTexts as tx, pageState, pageStatusText, quickSites, retryLabel } from '@/lib/linkTexts'

const props = defineProps<{
  /** Página abierta en el navegador de la clase (`null`: ninguna). */
  browser: BrowserView | null
  /** Enlace del punto actual. `null` en la navegación libre. */
  link: LinkInfo | null
  /** Dirección del enlace del punto actual, para «Abrir en otro navegador». */
  url: string | null
  /** Navegación libre («Navegador»). */
  adhoc?: boolean
  /** «Ocultar pantalla» está puesto. */
  blank: boolean
  projectorOpen: boolean
}>()

const ui = useUi()
const busy = ref(false)
const text = ref('')
const address = ref<HTMLInputElement>()

const b = computed(() => props.browser)
const state = computed(() => pageState(props.browser))
const open = computed(() => state.value !== 'closed' && state.value !== 'failed')
/** Es un video de otra plataforma (o lo que el profesor marcó «Como video»). */
const isVideo = computed(() => (props.browser ? props.browser.kind === 'video' : props.link?.target === 'browser_video'))
const status = computed(() => pageStatusText({ state: state.value, browser: props.browser, link: props.link, blank: props.blank, projectorOpen: props.projectorOpen }))
const retry = computed(() => retryLabel(props.browser?.error ?? null))
const video = computed(() => (open.value ? (props.browser?.video ?? null) : null))
const playing = computed(() => !!video.value && !video.value.paused && !video.value.ended)
const seekBar = computed(() => {
  const v = video.value
  return v && v.d ? Math.min(100, (v.t / v.d) * 100) : 0
})
/** Renglón de estado: la frase del caso o, si no hace falta ninguna, qué es lo que está abierto. */
const statusLine = computed(() => {
  if (status.value) return status.value
  if (isVideo.value) return props.link?.label ?? 'Video en línea'
  return props.adhoc && props.browser ? `Página web: ${props.browser.site}` : ''
})
/** Mientras la página se proyecta sin novedad, lo dice el recuadro de arriba: aquí no hace falta repetirlo. */
const showStatus = computed(() => state.value !== 'shown' || isVideo.value || !!status.value || !!props.adhoc || !!props.browser?.loading)
/** La fila de la dirección: mientras se muestra la página y siempre en la navegación libre. */
const showAddress = computed(() => props.adhoc || (!isVideo.value && state.value === 'shown'))
// El video existe pero no se deja manejar desde aquí (la página lo dibuja a su manera).
// Solo se dice cuando la página lleva unos segundos cargada y sigue sin aparecer: muchos
// reproductores crean el video un momento después de abrir, o al pulsar «Reproducir».
const videoMissing = computed(() => isVideo.value && open.value && !props.browser?.loading && !video.value)
const missingForAWhile = ref(false)
let missingTimer: number | undefined
watch(
  videoMissing,
  (missing) => {
    window.clearTimeout(missingTimer)
    missingForAWhile.value = false
    if (missing) missingTimer = window.setTimeout(() => (missingForAWhile.value = true), 3000)
  },
  { immediate: true },
)
onBeforeUnmount(() => window.clearTimeout(missingTimer))
// Después de «Reproducir» se espera a que arranque: si no arranca, lo dice el aviso de abajo.
const noVideoControls = computed(() => videoMissing.value && missingForAWhile.value && !props.browser?.playAsked && !props.browser?.noVideoYet)

/** Ejecuta una acción mostrando el error (si lo hay); mientras tanto los botones esperan. */
async function act(fn: () => Promise<unknown>) {
  if (busy.value) return
  busy.value = true
  try {
    await ui.attempt(fn)
  } finally {
    busy.value = false
  }
}
/** Órdenes rápidas a la página abierta (no bloquean los botones). */
const send = (fn: () => Promise<unknown>) => ui.attempt(fn)

async function go(to?: string) {
  const t = (to ?? text.value).trim()
  if (!t) return
  // El foco vuelve a la clase: así B y las flechas siguen funcionando.
  address.value?.blur()
  await act(() => api.browser.go(t))
}
function openExternal() {
  const u = props.url
  if (u) platform.openExternal(u).catch((e) => ui.error(e))
}
/** Suelta el control después de usarlo, para que las teclas de la clase sigan funcionando. */
function release(e: Event) {
  ;(e.target as HTMLElement).blur()
}

onMounted(() => {
  if (props.adhoc && !props.browser) address.value?.focus()
})
</script>

<template>
  <div class="bc" :class="{ 'bc--playing': isVideo && open }" data-testid="browser-controls" :data-state="state" :data-kind="isVideo ? 'video' : 'page'">
    <!-- Qué pasa con la página y qué se puede hacer ahora -->
    <div v-if="showStatus" class="row">
      <component :is="state === 'failed' ? TriangleAlert : isVideo ? Video : Globe" :size="22" :color="state === 'failed' ? 'var(--warn)' : undefined" style="flex: 0 0 auto" />
      <span class="spacer bc-text" data-testid="browser-status">
        <template v-if="state === 'closed' && link && !isVideo">Página web: <strong>{{ link.site }}</strong>. Necesita Internet.</template>
        <template v-else>{{ statusLine }}</template>
      </span>
      <span v-if="open && b?.loading" class="subtle" data-testid="browser-loading">Cargando…</span>

      <template v-if="state === 'closed' && !adhoc">
        <button v-if="isVideo" class="btn btn-primary btn-lg" :disabled="busy" data-testid="video-toggle" @click="act(() => api.classroom.video('play'))">
          <Play :size="22" /> Reproducir
        </button>
        <button v-else class="btn btn-primary btn-lg" :disabled="busy" data-testid="browser-show" @click="act(() => api.browser.open('students'))">
          <MonitorUp :size="20" /> {{ tx.show }}
        </button>
        <button class="btn" :disabled="busy" data-testid="browser-private" @click="act(() => api.browser.open('private'))"><Eye :size="18" /> {{ tx.onlyMe }}</button>
        <button class="btn btn-ghost btn-sm" data-testid="browser-external" @click="openExternal"><ExternalLink :size="16" /> {{ tx.external }}</button>
      </template>

      <template v-else-if="state === 'failed'">
        <button v-if="retry" class="btn btn-primary" :disabled="busy" data-testid="browser-retry" @click="act(() => api.browser.command('retry'))">
          <RotateCw :size="18" /> {{ retry }}
        </button>
        <button v-if="!adhoc" class="btn btn-ghost btn-sm" data-testid="browser-external" @click="openExternal"><ExternalLink :size="16" /> {{ tx.external }}</button>
      </template>

      <template v-else-if="state === 'private' || state === 'kept'">
        <button class="btn btn-primary btn-lg" :disabled="busy" data-testid="browser-show" @click="act(() => api.browser.place('students'))">
          <MonitorUp :size="20" /> {{ tx.show }}
        </button>
        <button v-if="state === 'kept'" class="btn" :disabled="busy" data-testid="browser-private" @click="act(() => api.browser.place('private'))">
          <Eye :size="18" /> {{ tx.onlyMe }}
        </button>
      </template>

      <button v-if="state === 'shown' && isVideo" class="btn" :disabled="busy" data-testid="browser-bring" @click="act(() => api.browser.place('private'))">
        <MonitorDown :size="18" /> {{ tx.bring }}
      </button>
      <button v-if="adhoc" class="btn" data-testid="browser-back" @click="act(() => api.browser.close())">
        {{ tx.backToContent }}
      </button>
      <button v-else-if="state !== 'closed' && (state !== 'shown' || isVideo)" class="btn" data-testid="browser-close" @click="act(() => api.browser.close())">
        <X :size="18" /> {{ tx.close }}
      </button>
    </div>

    <!-- Dirección o búsqueda -->
    <form v-if="showAddress" class="row bc-address" @submit.prevent="go()">
      <template v-if="open">
        <button type="button" class="btn" :disabled="!b?.canBack" data-testid="browser-back-page" @click="send(() => api.browser.command('back'))"><ArrowLeft :size="18" /> Atrás</button>
        <button type="button" class="btn" :disabled="!b?.canForward" data-testid="browser-forward" @click="send(() => api.browser.command('forward'))">
          Adelante <ArrowRight :size="18" />
        </button>
        <button type="button" class="btn btn-icon" aria-label="Recargar" title="Recargar" data-testid="browser-reload" @click="send(() => api.browser.command('reload'))">
          <RotateCw :size="18" />
        </button>
      </template>
      <input
        ref="address"
        v-model="text"
        class="input spacer"
        style="min-width: 220px"
        :placeholder="tx.addressPlaceholder"
        :aria-label="tx.addressPlaceholder"
        autocomplete="off"
        spellcheck="false"
        data-testid="browser-address"
        @focus="address?.select()"
        @keydown.esc.stop.prevent="address?.blur()"
      />
      <button type="submit" class="btn btn-primary" :disabled="busy || !text.trim()" data-testid="browser-go">{{ tx.go }}</button>
    </form>
    <div v-if="adhoc" class="chips" data-testid="browser-quick">
      <button v-for="q in quickSites" :key="q.label" class="chip" :disabled="busy" @click="go(q.address)">{{ q.label }}</button>
    </div>

    <!-- Página que se está mostrando -->
    <div v-if="state === 'shown' && !isVideo" class="row">
      <button class="btn" data-testid="browser-up" @click="send(() => api.browser.command('scroll', { value: -0.85 }))"><ArrowUp :size="18" /> Subir</button>
      <button class="btn" data-testid="browser-down" @click="send(() => api.browser.command('scroll', { value: 0.85 }))"><ArrowDown :size="18" /> Bajar</button>
      <button class="btn" data-testid="browser-zoom-out" @click="send(() => api.browser.command('zoom', { value: -1 }))">Letra −</button>
      <button class="btn" data-testid="browser-zoom-in" @click="send(() => api.browser.command('zoom', { value: 1 }))">Letra +</button>
      <span class="spacer" />
      <button class="btn" :disabled="busy" data-testid="browser-bring" @click="act(() => api.browser.place('private'))">{{ tx.bring }}</button>
      <button v-if="!adhoc" class="btn" data-testid="browser-close" @click="act(() => api.browser.close())">{{ tx.close }}</button>
    </div>

    <!-- Video de la página -->
    <div v-if="open && (isVideo || video)" class="row bc-video" data-testid="browser-video">
      <template v-if="video">
        <button class="btn btn-lg" aria-label="Retroceder 10 segundos" @click="send(() => api.classroom.video('seek_by', -10))"><Rewind :size="20" /></button>
      </template>
      <button class="btn btn-primary btn-lg" :disabled="busy" data-testid="video-toggle" @click="act(() => api.classroom.video(playing ? 'pause' : 'play'))">
        <component :is="playing ? Pause : Play" :size="22" /> {{ playing ? 'Pausar' : 'Reproducir' }}
      </button>
      <template v-if="video">
        <button class="btn btn-lg" aria-label="Avanzar 10 segundos" @click="send(() => api.classroom.video('seek_by', 10))"><FastForward :size="20" /></button>
        <div class="spacer col" style="gap: 4px; min-width: 120px">
          <div class="timebar-track" style="height: 10px"><div class="k-content" data-testid="browser-video-bar" :style="{ width: `${seekBar}%` }" /></div>
          <span class="subtle mono" data-testid="browser-video-time">{{ formatDuration(video.t) }} / {{ formatDuration(video.d) || '–:––' }}</span>
        </div>
        <label class="row small">Volumen
          <input type="range" min="0" max="1" step="0.1" :value="video.vol" aria-label="Volumen" @change="send(() => api.classroom.video('volume', Number(($event.target as HTMLInputElement).value))); release($event)" />
        </label>
      </template>
      <span v-else class="spacer" />
      <button
        class="btn bc-switch"
        role="switch"
        :aria-checked="!!b?.cinema"
        data-testid="browser-cinema"
        title="Muestra solo el video, sin el resto de la página."
        @click="send(() => api.browser.command('cinema', { on: !b?.cinema }))"
      >
        <span class="bc-switch-dot" /> {{ tx.onlyVideo }}
      </button>
      <template v-if="isVideo">
        <button v-if="(b?.variants ?? 0) > 1" class="btn btn-sm" :disabled="busy" data-testid="browser-variant" @click="act(() => api.browser.command('variant'))">
          <Shuffle :size="16" /> {{ tx.tryOtherWay }}
        </button>
        <button v-if="!adhoc" class="btn btn-ghost btn-sm" data-testid="browser-external" @click="openExternal"><ExternalLink :size="16" /> {{ tx.external }}</button>
      </template>
    </div>

    <p v-if="noVideoControls" class="hint bc-note" style="margin: 0" data-testid="browser-no-video">{{ tx.noVideoControls }}</p>
    <div v-if="open && b?.noVideoYet" class="notice notice-warn bc-note" data-testid="browser-watchdog">
      <TriangleAlert :size="20" class="icon" />
      <span class="spacer">{{ tx.videoDidNotStart }}</span>
      <button v-if="(b?.variants ?? 0) > 1" class="btn btn-sm" :disabled="busy" @click="act(() => api.browser.command('variant'))">{{ tx.tryOtherWay }}</button>
      <button v-if="state === 'shown'" class="btn btn-sm" :disabled="busy" @click="act(() => api.browser.place('private'))">{{ tx.onlyMe }}</button>
      <button v-if="!adhoc" class="btn btn-sm" @click="openExternal">{{ tx.external }}</button>
    </div>
  </div>
</template>

<style scoped>
.bc {
  flex: 1;
  min-width: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
}
.bc-text {
  min-width: 200px;
}
/* Con un video abierto, lo primero son sus controles (y el aviso, si lo hay). */
.bc--playing .bc-video {
  order: -2;
}
.bc--playing .bc-note {
  order: -1;
}
.bc-address {
  flex-wrap: nowrap;
}
.bc-switch {
  gap: 8px;
}
.bc-switch-dot {
  width: 34px;
  height: 20px;
  border-radius: 99px;
  background: var(--border-strong);
  position: relative;
  transition: background 0.15s;
}
.bc-switch-dot::after {
  content: '';
  position: absolute;
  top: 2px;
  left: 2px;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: #fff;
  transition: transform 0.15s;
}
.bc-switch[aria-checked='true'] .bc-switch-dot {
  background: var(--blue);
}
.bc-switch[aria-checked='true'] .bc-switch-dot::after {
  transform: translateX(14px);
}
</style>
