<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { platform } from '../platform'
import type { VideoStatus } from '../types'

const props = defineProps<{
  resourceId?: string
  /** Dirección de un video en Internet (en lugar de uno de la biblioteca). */
  src?: string
  playing: boolean
  positionS: number
  atMs: number
  volume: number
  muted?: boolean
  /** Solo la pantalla que suena informa el avance al núcleo. */
  report?: boolean
}>()
const emit = defineEmits<{ status: [s: VideoStatus] }>()

const video = ref<HTMLVideoElement>()
const error = ref(false)
let lastReport = 0

function target(): number {
  return props.playing ? props.positionS + Math.max(0, Date.now() - props.atMs) / 1000 : props.positionS
}

async function sync() {
  const v = video.value
  if (!v) return
  v.volume = Math.min(1, Math.max(0, props.volume))
  v.muted = !!props.muted
  const t = target()
  if (Number.isFinite(t) && Math.abs(v.currentTime - t) > 0.6) {
    try {
      v.currentTime = t
    } catch {
      /* el video aún no cargó */
    }
  }
  if (props.playing && v.paused && !v.ended) {
    try {
      await v.play()
    } catch {
      // Si el sistema bloquea el sonido automático, se reproduce sin sonido.
      v.muted = true
      await v.play().catch(() => {})
    }
  } else if (!props.playing && !v.paused) {
    v.pause()
  }
}

function report(force = false) {
  const v = video.value
  if (!props.report || !v) return
  const now = Date.now()
  if (!force && now - lastReport < 900) return
  lastReport = now
  emit('status', {
    positionS: v.currentTime,
    durationS: Number.isFinite(v.duration) ? v.duration : null,
    ended: v.ended,
    error: error.value,
  })
}

watch(() => [props.resourceId, props.src, props.playing, props.positionS, props.atMs, props.volume, props.muted], sync)
onMounted(sync)
onBeforeUnmount(() => video.value?.pause())
</script>

<template>
  <div class="video-box">
    <video
      v-show="!error"
      ref="video"
      class="video-el"
      :src="src ?? platform.resourceUrl(resourceId ?? '')"
      preload="auto"
      playsinline
      @loadedmetadata="sync(); report(true)"
      @timeupdate="report()"
      @ended="report(true)"
      @error="error = true; report(true)"
    />
    <p v-if="error" class="stage-error">No se pudo reproducir el video.</p>
  </div>
</template>
