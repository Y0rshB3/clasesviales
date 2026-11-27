<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { renderPage } from '../pdf'

const props = defineProps<{ resourceId: string; page: number }>()
const emit = defineEmits<{ pageCount: [n: number] }>()

const box = ref<HTMLDivElement>()
const canvas = ref<HTMLCanvasElement>()
const error = ref(false)
let ro: ResizeObserver | null = null
let token = 0

async function draw() {
  if (!box.value || !canvas.value) return
  const { clientWidth: width, clientHeight: height } = box.value
  if (width < 10 || height < 10) return
  const my = ++token
  try {
    const r = await renderPage(canvas.value, props.resourceId, props.page, { width, height })
    if (my === token) {
      error.value = false
      emit('pageCount', r.pageCount)
    }
  } catch {
    if (my === token) error.value = true
  }
}

onMounted(() => {
  ro = new ResizeObserver(() => draw())
  if (box.value) ro.observe(box.value)
  draw()
})
onBeforeUnmount(() => ro?.disconnect())
watch(() => [props.resourceId, props.page], draw)
</script>

<template>
  <div ref="box" class="pdf-box">
    <canvas v-show="!error" ref="canvas" class="pdf-canvas" />
    <p v-if="error" class="stage-error">No se pudo abrir la presentación.</p>
  </div>
</template>
