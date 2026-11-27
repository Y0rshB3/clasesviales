<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Image, Link, Presentation, Video } from 'lucide-vue-next'
import type { Resource } from '@shared/types'
import { platform } from '@shared/platform'
import { renderPage } from '@shared/pdf'

const props = defineProps<{ resource: Resource }>()
const canvas = ref<HTMLCanvasElement>()
const failed = ref(false)

onMounted(async () => {
  if (props.resource.kind === 'pdf' && props.resource.status === 'ok' && canvas.value) {
    try {
      await renderPage(canvas.value, props.resource.id, 1, { width: 260, height: 160 })
    } catch {
      failed.value = true
    }
  }
})
</script>

<template>
  <div class="thumb">
    <canvas v-if="resource.kind === 'pdf' && !failed && resource.status === 'ok'" ref="canvas" />
    <img v-else-if="resource.kind === 'image' && resource.status === 'ok'" :src="platform.resourceUrl(resource.id)" alt="" loading="lazy" />
    <video v-else-if="resource.kind === 'video' && resource.status === 'ok'" :src="`${platform.resourceUrl(resource.id)}#t=1`" preload="metadata" muted />
    <component :is="{ pdf: Presentation, video: Video, image: Image, link: Link }[resource.kind]" v-else :size="40" />
  </div>
</template>
