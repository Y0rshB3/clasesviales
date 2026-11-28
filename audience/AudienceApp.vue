<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import AudienceStage from '../shared/components/AudienceStage.vue'
import { platform } from '../shared/platform'
import type { AudienceView, VideoStatus } from '../shared/types'

// Empieza siempre en espera (nunca muestra contenido antes de recibir la vista).
const view = ref<AudienceView>({ revision: 0, stage: { type: 'standby', title: null, subtitle: null } })
const idle = ref(false)
let idleTimer: number | undefined

function onKey(e: KeyboardEvent) {
  // Teclas de un presentador inalámbrico (si esta ventana tiene el foco).
  const map: Record<string, string> = {
    ArrowRight: 'next',
    PageDown: 'next',
    ArrowLeft: 'prev',
    PageUp: 'prev',
    b: 'blank',
    B: 'blank',
    '.': 'blank',
  }
  const action = map[e.key]
  if (action) {
    e.preventDefault()
    platform.invokeAudience('audience.key', { action }).catch(() => {})
  }
}

function onMove() {
  idle.value = false
  window.clearTimeout(idleTimer)
  idleTimer = window.setTimeout(() => (idle.value = true), 2000)
}

function onVideoStatus(s: VideoStatus) {
  platform.invokeAudience('audience.videoStatus', s).catch(() => {})
}

onMounted(() => {
  platform.subscribe('audience', (v) => {
    const next = v as AudienceView
    if (next.revision >= view.value.revision || next.revision === 0) view.value = next
  })
  window.addEventListener('keydown', onKey)
  window.addEventListener('mousemove', onMove)
  onMove()
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('mousemove', onMove)
})
</script>

<template>
  <div :class="{ 'hide-cursor': idle }" style="width: 100%; height: 100%">
    <AudienceStage :view="view" report-video @video-status="onVideoStatus" />
  </div>
</template>
