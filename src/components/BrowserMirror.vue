<script setup lang="ts">
// Recuadro de Mi pantalla mientras una página web se proyecta. Los alumnos ven la
// página de verdad en su pantalla; aquí el profesor ve una tarjeta con el título
// o, si el equipo puede, una foto de lo proyectado que se renueva sola. Un clic o
// la rueda sobre la foto se envían a la página.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Globe } from 'lucide-vue-next'
import type { BrowserView } from '@shared/types'
import { platform } from '@shared/platform'
import { api } from '@/services/api'
import { pointInPicture, wheelDelta, type PagePoint } from '@/lib/browserMirror'
import { browserTexts, mirrorCaption } from '@/lib/linkTexts'

const props = defineProps<{
  browser: BrowserView
  /** Este equipo puede dar una foto de lo proyectado. */
  preview: boolean
}>()

const img = ref<HTMLImageElement>()
/** Dirección de la foto que se pidió por última vez. */
const src = ref('')
/** La última foto pedida cargó bien (si no, se muestra la tarjeta). */
const ok = ref(false)
const marker = ref<{ left: string; top: string; id: number } | null>(null)
const caption = computed(() => mirrorCaption(props.browser))
const picture = computed(() => props.preview && ok.value)

// Se pide una foto a la vez: si llegan varias nuevas mientras carga, solo importa la última.
let pending = false
let requested = 0
function next() {
  if (pending || !props.preview) return
  const rev = props.browser.previewRev
  if (rev <= 0 || rev === requested) return
  requested = rev
  pending = true
  src.value = `${platform.resourceUrl('~navegador')}?r=${rev}`
}
function onLoad() {
  pending = false
  ok.value = true
  next()
}
function onError() {
  pending = false
  ok.value = false
  next()
}
watch(() => [props.preview, props.browser.previewRev], next, { immediate: true })

/** Posición de un clic o de la rueda dentro de la página (de 0 a 1). */
function pagePoint(e: MouseEvent): PagePoint | null {
  const el = img.value
  if (!el || !picture.value) return null
  const r = el.getBoundingClientRect()
  return pointInPicture({ left: r.left, top: r.top, width: r.width, height: r.height }, el.naturalWidth, el.naturalHeight, e.clientX, e.clientY)
}

let markerId = 0
function onClick(e: MouseEvent) {
  const p = pagePoint(e)
  if (!p) return
  const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
  const id = ++markerId
  marker.value = { left: `${e.clientX - box.left}px`, top: `${e.clientY - box.top}px`, id }
  window.setTimeout(() => {
    if (marker.value?.id === id) marker.value = null
  }, 600)
  api.browser.command('click', p).catch(() => {})
}

// La rueda gira muchas veces por segundo: se junta y se envía cada 80 ms.
let wheelDy = 0
let wheelAt: PagePoint | null = null
let wheelTimer: number | undefined
function onWheel(e: WheelEvent) {
  const p = pagePoint(e)
  if (!p) return
  e.preventDefault()
  wheelDy += wheelDelta(e.deltaY, e.deltaMode)
  wheelAt = p
  wheelTimer ??= window.setTimeout(() => {
    wheelTimer = undefined
    const dy = Math.round(wheelDy)
    wheelDy = 0
    if (dy !== 0 && wheelAt) api.browser.command('wheel', { ...wheelAt, value: dy }).catch(() => {})
  }, 80)
}

const box = ref<HTMLElement>()
onMounted(() => box.value?.addEventListener('wheel', onWheel, { passive: false }))
onBeforeUnmount(() => {
  box.value?.removeEventListener('wheel', onWheel)
  window.clearTimeout(wheelTimer)
})
</script>

<template>
  <div class="bm" data-testid="browser-mirror" :data-picture="picture">
    <div ref="box" class="bm-view" :class="{ 'bm-view--picture': picture }" @click="onClick">
      <img
        v-if="src"
        v-show="picture"
        ref="img"
        class="bm-img"
        :src="src"
        alt="Foto de la página que ven los alumnos"
        draggable="false"
        data-testid="browser-preview"
        @load="onLoad"
        @error="onError"
      />
      <span v-if="marker" :key="marker.id" class="bm-marker" :style="{ left: marker.left, top: marker.top }" />
      <div v-if="!picture" class="bm-card" data-testid="browser-mirror-card">
        <Globe :size="44" />
        <p class="bm-lead">{{ caption.lead }}</p>
        <p class="bm-title">{{ caption.title }}</p>
        <p v-if="caption.site" class="bm-site">{{ caption.site }}</p>
        <p class="bm-hint">{{ browserTexts.mirrorHint }}</p>
      </div>
    </div>
    <p v-if="picture" class="bm-caption" data-testid="browser-mirror-caption">
      <span class="ellipsis">
        {{ caption.lead }} <strong>{{ caption.title }}</strong><span v-if="caption.site"> · {{ caption.site }}</span>
      </span>
      <span class="bm-caption-hint">{{ browserTexts.mirrorPictureHint }}</span>
    </p>
  </div>
</template>

<style scoped>
.bm {
  width: 100%;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: #0b1220;
  color: #f8fafc;
  container-type: size;
}
.bm-view {
  position: relative;
  flex: 1;
  min-height: 0;
  display: grid;
  place-items: center;
  overflow: hidden;
}
.bm-view--picture {
  cursor: pointer;
  background: #000;
}
.bm-img {
  /* Ocupa todo el recuadro y la foto se ve entera dentro (con franjas si hace falta). */
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  user-select: none;
}
.bm-marker {
  position: absolute;
  width: 26px;
  height: 26px;
  margin: -13px 0 0 -13px;
  border-radius: 50%;
  border: 3px solid #fbbf24;
  pointer-events: none;
  animation: bm-ping 0.6s ease-out forwards;
}
@keyframes bm-ping {
  from {
    transform: scale(0.4);
    opacity: 1;
  }
  to {
    transform: scale(1.6);
    opacity: 0;
  }
}
.bm-card {
  text-align: center;
  padding: 16px 28px;
  max-width: 720px;
  display: grid;
  justify-items: center;
  gap: 6px;
  color: #93c5fd;
}
.bm-card p {
  margin: 0;
}
.bm-lead {
  color: #94a3b8;
  font-size: 16px;
}
.bm-title {
  color: #f8fafc;
  font-size: 26px;
  font-weight: 700;
  line-height: 1.2;
  overflow-wrap: anywhere;
}
.bm-site {
  color: #93c5fd;
  font-size: 17px;
}
.bm-hint {
  color: #cbd5e1;
  font-size: 14.5px;
  margin-top: 10px !important;
}
.bm-caption {
  margin: 0;
  display: flex;
  gap: 16px;
  align-items: center;
  padding: 6px 12px;
  font-size: 13.5px;
  background: #111a2e;
  color: #e2e8f0;
}
.bm-caption .ellipsis {
  flex: 1;
  min-width: 0;
}
.bm-caption-hint {
  flex: 0 0 auto;
  color: #94a3b8;
}
/* En una ventana pequeña el recuadro se encoge: queda lo esencial. */
@container (max-height: 250px) {
  .bm-card svg,
  .bm-hint {
    display: none;
  }
  .bm-title {
    font-size: 21px;
  }
}
@container (max-width: 560px) {
  .bm-caption-hint {
    display: none;
  }
}
</style>
