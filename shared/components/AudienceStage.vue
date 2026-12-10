<script setup lang="ts">
// Lo que ven los alumnos. Recibe SOLO un AudienceView (sin datos privados).
// Se usa en la pantalla de alumnos y como "copia en vivo" en Mi pantalla.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { AudienceView, SlideTextBox, VideoStatus } from '../types'
import { platform } from '../platform'
import { formatClock } from '../time'
import { optionLabel } from '../format'
import PdfCanvas from './PdfCanvas.vue'
import VideoPlayer from './VideoPlayer.vue'
import OnlineVideoPlayer from './OnlineVideoPlayer.vue'
import SlideView from './SlideView.vue'
import ArticleBody from './ArticleBody.vue'

const props = defineProps<{
  view: AudienceView
  /** Copia en Mi pantalla: el video va sin sonido si el proyector está abierto. */
  muted?: boolean
  reportVideo?: boolean
  /** Editor de diapositivas: textos de un PowerPoint que se escriben ahí mismo. */
  edit?: { boxes: SlideTextBox[]; active: string | null }
}>()
const emit = defineEmits<{ videoStatus: [s: VideoStatus]; activate: [id: string | null]; change: [id: string, text: string] }>()

const now = ref(Date.now())
let timer: number | undefined
onMounted(() => (timer = window.setInterval(() => (now.value = Date.now()), 250)))
onBeforeUnmount(() => window.clearInterval(timer))

const stage = computed(() => props.view.stage)

const remaining = computed(() => {
  const s = stage.value
  if (s.type === 'countdown') return Math.max(0, s.endsAtMs - now.value)
  if (s.type === 'question' && s.endsAtMs) return Math.max(0, s.endsAtMs - now.value)
  return 0
})

const maxCount = computed(() => {
  const s = stage.value
  if (s.type !== 'question' || !s.counts) return 1
  return Math.max(1, ...s.counts)
})

function percent(i: number): number {
  const s = stage.value
  if (s.type !== 'question' || !s.counts) return 0
  const total = s.counts.reduce((a, b) => a + b, 0)
  return total === 0 ? 0 : Math.round((s.counts[i] * 100) / total)
}

/** Bajo el título de una página web: qué es. Si el título ya lo dice, el nombre del sitio. */
const webSubtitle = computed(() => {
  const st = props.view.stage
  if (st.type !== 'web_page') return ''
  const kind = st.kind === 'video' ? 'Video en línea' : 'Página web'
  return st.title === kind && st.site ? st.site : kind
})

// Artículos: el núcleo reparte el texto largo en pantallas pensando en un proyector
// ancho (16:9). Si la pantalla es más angosta o la letra instalada es más ancha y
// aun así no cabe, aquí se achica la letra poco a poco hasta que quepa.
const articleBody = ref<HTMLElement | null>(null)
let articleObserver: ResizeObserver | undefined
function fitArticle() {
  const el = articleBody.value
  if (!el) return
  let fit = 1
  el.style.setProperty('--fit', '1')
  while (fit > 0.6 && el.scrollHeight > el.clientHeight + 1) {
    fit = Math.round((fit - 0.05) * 100) / 100
    el.style.setProperty('--fit', String(fit))
  }
}
watch(articleBody, (el) => {
  articleObserver?.disconnect()
  articleObserver = undefined
  if (!el) return
  fitArticle()
  if (typeof ResizeObserver !== 'undefined') {
    articleObserver = new ResizeObserver(fitArticle)
    articleObserver.observe(el)
  }
})
watch(stage, fitArticle, { flush: 'post' })
onBeforeUnmount(() => articleObserver?.disconnect())
</script>

<template>
  <div class="stage" :class="`stage--${stage.type}`" data-testid="audience-stage" :data-stage="stage.type">
    <!-- Espera -->
    <div v-if="stage.type === 'standby'" class="standby">
      <svg class="standby-logo" viewBox="0 0 64 64" aria-hidden="true">
        <path d="M14 44V22l18-8 18 8v22" fill="none" stroke="currentColor" stroke-width="4" stroke-linejoin="round" />
        <rect x="22" y="28" width="20" height="12" rx="2" fill="currentColor" />
      </svg>
      <h1 v-if="stage.title" class="standby-title">{{ stage.title }}</h1>
      <p v-if="stage.subtitle" class="standby-sub">{{ stage.subtitle }}</p>
    </div>

    <!-- Presentación -->
    <PdfCanvas v-else-if="stage.type === 'pdf'" :resource-id="stage.resourceId" :page="stage.page" />

    <!-- Imagen -->
    <div v-else-if="stage.type === 'image'" class="image-box">
      <img :src="platform.resourceUrl(stage.resourceId)" alt="" class="image-el" />
    </div>

    <!-- Video -->
    <VideoPlayer
      v-else-if="stage.type === 'video'"
      :resource-id="stage.resourceId"
      :playing="stage.playing"
      :position-s="stage.positionS"
      :at-ms="stage.atMs"
      :volume="stage.volume"
      :muted="muted"
      :report="reportVideo"
      @status="emit('videoStatus', $event)"
    />

    <!-- Diapositiva propia -->
    <SlideView
      v-else-if="stage.type === 'slide'"
      :slide="stage.slide"
      :edit="edit"
      @activate="(id) => emit('activate', id)"
      @change="(id, t) => emit('change', id, t)"
    />

    <!-- Video en línea (YouTube, Vimeo o un archivo en Internet) -->
    <template v-else-if="stage.type === 'online_video'">
      <VideoPlayer
        v-if="stage.provider === 'file'"
        :src="stage.embedUrl"
        :playing="stage.playing"
        :position-s="stage.positionS"
        :at-ms="stage.atMs"
        :volume="stage.volume"
        :muted="muted"
        :report="reportVideo"
        @status="emit('videoStatus', $event)"
      />
      <!-- En Mi pantalla, con el proyector abierto, no se reproduce dos veces. -->
      <div v-else-if="muted" class="online-mirror" data-testid="online-video-mirror">
        <img v-if="stage.thumbnailUrl" :src="stage.thumbnailUrl" alt="" class="online-thumb" />
        <p class="online-label">{{ stage.playing ? '▶' : '❚❚' }} {{ stage.title }} · se reproduce en el proyector</p>
      </div>
      <OnlineVideoPlayer
        v-else
        :provider="stage.provider"
        :embed-url="stage.embedUrl"
        :playing="stage.playing"
        :position-s="stage.positionS"
        :at-ms="stage.atMs"
        :volume="stage.volume"
        :report="reportVideo"
        @status="emit('videoStatus', $event)"
      />
    </template>

    <!-- Enlace en línea -->
    <div v-else-if="stage.type === 'link'" class="standby">
      <h1 class="standby-title">{{ stage.title }}</h1>
      <p class="standby-sub">Contenido en línea</p>
    </div>

    <!-- Página web o video de otra plataforma: se ve en la ventana del navegador de la
         clase, encima de esta tarjeta. Aquí nunca hay dirección ni título de la página. -->
    <div v-else-if="stage.type === 'web_page'" class="standby" data-testid="web-page-card" :data-state="stage.state">
      <h1 class="standby-title">{{ stage.title }}</h1>
      <p class="standby-sub">{{ webSubtitle }}</p>
      <p v-if="stage.state === 'offline'" class="web-note" data-testid="web-page-note">No hay Internet. Esta página no se puede mostrar ahora.</p>
      <p v-else-if="stage.state === 'failed'" class="web-note" data-testid="web-page-note">Esta página no se pudo abrir.</p>
    </div>

    <!-- Artículo -->
    <article v-else-if="stage.type === 'article'" class="article">
      <p class="article-source" data-testid="article-source">
        {{ stage.sourceName }}<span v-if="stage.page" data-testid="article-source-page"> · pág. {{ stage.page }}</span>
      </p>
      <h1 class="article-title">
        <span v-if="stage.label">{{ stage.label }}</span>
        <span v-if="stage.label && stage.title"> · </span>{{ stage.title }}
      </h1>
      <div ref="articleBody" class="article-body" data-testid="article-body">
        <template v-if="stage.summary">
          <p class="article-summary-label">En palabras simples</p>
          <div class="article-summary">{{ stage.summary }}</div>
          <div class="article-text article-text--official"><ArticleBody :text="stage.text" :modifications="stage.modifications" /></div>
        </template>
        <div v-else class="article-text" :class="`article-text--${stage.size}`">
          <ArticleBody :text="stage.text" :modifications="stage.modifications" />
        </div>
      </div>
      <p v-if="stage.pendingValidation" class="article-note">Texto pendiente de validación con la fuente oficial.</p>
      <p v-if="stage.parts > 1" class="article-page" data-testid="article-page">{{ stage.part }} de {{ stage.parts }}</p>
    </article>

    <!-- Pregunta -->
    <div v-else-if="stage.type === 'question'" class="question">
      <div class="q-head">
        <span v-if="stage.live && stage.phase === 'asking'" class="q-chip">
          {{ stage.answered ?? 0 }} de {{ stage.participants ?? 0 }} respondieron
        </span>
        <span v-if="stage.phase === 'closed'" class="q-chip">Respuestas cerradas</span>
        <span v-if="stage.endsAtMs && stage.phase === 'asking'" class="q-chip q-chip--timer">{{ formatClock(remaining) }}</span>
        <span v-if="stage.live && stage.joinPin && stage.phase === 'asking'" class="q-chip q-chip--join">
          {{ stage.joinUrl?.replace('http://', '') }} · código {{ stage.joinPin }}
        </span>
      </div>
      <h1 class="q-text">{{ stage.text }}</h1>
      <ol class="q-options">
        <li
          v-for="(opt, i) in stage.options"
          :key="i"
          class="q-opt"
          :class="{
            'q-opt--correct': stage.correctIndex === i,
            'q-opt--dim': stage.correctIndex !== null && stage.correctIndex !== i,
          }"
          :data-option="i"
        >
          <span class="q-letter" :class="`c${i}`">{{ optionLabel(i) }}</span>
          <span class="q-opt-text">{{ opt }}</span>
          <span v-if="stage.correctIndex === i" class="q-check" aria-label="Respuesta correcta">✔</span>
          <span v-if="stage.counts" class="q-bar" :style="{ width: `${(stage.counts[i] / maxCount) * 100}%` }" />
          <span v-if="stage.counts" class="q-count">{{ stage.counts[i] }} · {{ percent(i) }} %</span>
        </li>
      </ol>
      <div v-if="stage.phase === 'revealed' && (stage.explanation || stage.references.length)" class="q-explain">
        <p v-if="stage.explanation">{{ stage.explanation }}</p>
        <p v-if="stage.references.length" class="q-refs">{{ stage.references.join(' · ') }}</p>
      </div>
    </div>

    <!-- Cuenta regresiva -->
    <div v-else-if="stage.type === 'countdown'" class="countdown">
      <p class="countdown-msg">{{ stage.message }}</p>
      <p class="countdown-time" data-testid="countdown">{{ remaining > 0 ? formatClock(remaining) : '¡Seguimos!' }}</p>
    </div>

    <!-- Unirse con el celular -->
    <div v-else-if="stage.type === 'join'" class="join">
      <div class="join-qr" v-html="stage.qrSvg" />
      <div class="join-info">
        <h1 class="join-title">Responde con tu celular</h1>
        <ol class="join-steps">
          <li v-if="stage.wifiName">Conéctate al WiFi <strong>{{ stage.wifiName }}</strong></li>
          <li v-else>Conéctate al WiFi del aula</li>
          <li>Escanea el código QR con la cámara</li>
          <li>O escribe <strong class="join-url">{{ stage.url.replace('http://', '') }}</strong></li>
        </ol>
        <p class="join-pin">Código: <strong data-testid="join-pin">{{ stage.pin }}</strong></p>
        <p class="join-count">{{ stage.connected }} {{ stage.connected === 1 ? 'conectado' : 'conectados' }}</p>
        <p class="join-hint">Si tu celular dice «sin Internet», elige «Mantener conexión».</p>
      </div>
    </div>
  </div>
</template>
