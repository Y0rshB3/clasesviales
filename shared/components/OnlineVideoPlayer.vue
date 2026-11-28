<script setup lang="ts">
// Video de YouTube o Vimeo incrustado en la pantalla de alumnos. Se controla desde
// Mi pantalla con mensajes al reproductor (reproducir, pausar, ir a un segundo,
// volumen), igual que un video de la biblioteca. Necesita Internet.
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { VideoProvider, VideoStatus } from '../types'

const props = defineProps<{
  provider: VideoProvider
  embedUrl: string
  playing: boolean
  positionS: number
  atMs: number
  volume: number
  /** Solo la pantalla que suena informa el avance al núcleo. */
  report?: boolean
}>()
const emit = defineEmits<{ status: [s: VideoStatus] }>()

const frame = ref<HTMLIFrameElement>()
const ready = ref(false)
let current = 0
let duration: number | null = null
let ended = false
let lastReport = 0
let lastSeekTarget = -1
let poll: number | undefined

const origin = props.provider === 'youtube' ? 'https://www.youtube-nocookie.com' : 'https://player.vimeo.com'

function post(msg: object) {
  frame.value?.contentWindow?.postMessage(JSON.stringify(msg), origin)
}
function command(func: string, args: unknown[] = []) {
  if (props.provider === 'youtube') post({ event: 'command', func, args })
}
function vimeo(method: string, value?: unknown) {
  if (props.provider === 'vimeo') post(value === undefined ? { method } : { method, value })
}

function target(): number {
  return props.playing ? props.positionS + Math.max(0, Date.now() - props.atMs) / 1000 : props.positionS
}

function sync() {
  if (!ready.value) return
  const t = target()
  // Solo se salta si la diferencia es clara (el reproductor informa su tiempo cada ~0,25 s).
  if (Math.abs(current - t) > 2 && Math.abs(lastSeekTarget - t) > 1) {
    lastSeekTarget = t
    command('seekTo', [t, true])
    vimeo('setCurrentTime', t)
  }
  const vol = Math.round(Math.min(1, Math.max(0, props.volume)) * 100)
  command('setVolume', [vol])
  command(vol === 0 ? 'mute' : 'unMute')
  vimeo('setVolume', vol / 100)
  if (props.playing) {
    command('playVideo')
    vimeo('play')
  } else {
    command('pauseVideo')
    vimeo('pause')
  }
}

function report(force = false) {
  if (!props.report) return
  const now = Date.now()
  if (!force && now - lastReport < 900) return
  lastReport = now
  emit('status', { positionS: current, durationS: duration, ended, error: false })
}

function onMessage(e: MessageEvent) {
  if (e.origin !== origin || e.source !== frame.value?.contentWindow) return
  let data: Record<string, unknown>
  try {
    data = typeof e.data === 'string' ? JSON.parse(e.data) : e.data
  } catch {
    return
  }
  if (props.provider === 'youtube') {
    if (data.event === 'onReady' || (data.event === 'initialDelivery' && !ready.value)) {
      ready.value = true
      sync()
    }
    const info = data.info as Record<string, unknown> | undefined
    if (info && typeof info === 'object') {
      if (typeof info.currentTime === 'number') current = info.currentTime
      if (typeof info.duration === 'number' && info.duration > 0) duration = info.duration
      if (typeof info.playerState === 'number') ended = info.playerState === 0
      report(ended)
    }
  } else {
    if (data.event === 'ready') {
      ready.value = true
      for (const ev of ['timeupdate', 'ended']) vimeo('addEventListener', ev)
      sync()
    }
    const d = data.data as Record<string, unknown> | undefined
    if (data.event === 'timeupdate' && d) {
      if (typeof d.seconds === 'number') current = d.seconds
      if (typeof d.duration === 'number') duration = d.duration
      report()
    }
    if (data.event === 'ended') {
      ended = true
      report(true)
    }
  }
}

function onLoad() {
  // YouTube: pide que el reproductor avise su estado (y así se sabe cuándo está listo).
  if (props.provider === 'youtube') {
    post({ event: 'listening', id: 'aula', channel: 'widget' })
    window.setTimeout(() => {
      // Si no avisó, se intenta igual.
      if (!ready.value) {
        ready.value = true
        sync()
      }
    }, 2500)
  }
}

watch(() => [props.embedUrl, props.playing, props.positionS, props.atMs, props.volume], sync)
onMounted(() => {
  window.addEventListener('message', onMessage)
  // Mientras se reproduce, se corrige la posición si se desfasa.
  poll = window.setInterval(() => props.playing && sync(), 3000)
})
onBeforeUnmount(() => {
  window.removeEventListener('message', onMessage)
  window.clearInterval(poll)
  command('pauseVideo')
  vimeo('pause')
})
</script>

<template>
  <div class="video-box" data-testid="online-video">
    <iframe
      ref="frame"
      class="online-video-frame"
      :src="embedUrl"
      title="Video en línea"
      allow="autoplay; encrypted-media; picture-in-picture; fullscreen"
      referrerpolicy="strict-origin-when-cross-origin"
      allowfullscreen
      @load="onLoad"
    />
  </div>
</template>

<style scoped>
.online-video-frame {
  width: 100%;
  height: 100%;
  border: 0;
  background: #000;
}
</style>
