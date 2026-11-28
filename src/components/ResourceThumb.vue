<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Image, LayoutPanelTop, Link, Presentation, Video } from 'lucide-vue-next'
import type { AudienceView, Resource } from '@shared/types'
import { platform } from '@shared/platform'
import { renderPage } from '@shared/pdf'
import { toPublic } from '@shared/slides'
import AudienceStage from '@shared/components/AudienceStage.vue'
import { api } from '@/services/api'

const props = defineProps<{ resource: Resource }>()
const canvas = ref<HTMLCanvasElement>()
const failed = ref(false)
const slide = ref<AudienceView | null>(null)

onMounted(async () => {
  if (props.resource.kind === 'slides') {
    const doc = await api.slides.get(props.resource.id).catch(() => null)
    const first = doc?.deck.slides[0]
    if (doc && first) slide.value = { revision: 1, stage: { type: 'slide', index: 1, total: doc.deck.slides.length, slide: toPublic(first, doc.deck.theme) } }
    return
  }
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
    <div v-if="resource.kind === 'slides' && slide" style="width: 100%; height: 100%; pointer-events: none"><AudienceStage :view="slide" /></div>
    <canvas v-else-if="resource.kind === 'pdf' && !failed && resource.status === 'ok'" ref="canvas" />
    <img v-else-if="resource.kind === 'image' && resource.status === 'ok'" :src="platform.resourceUrl(resource.id)" alt="" loading="lazy" />
    <video v-else-if="resource.kind === 'video' && resource.status === 'ok'" :src="`${platform.resourceUrl(resource.id)}#t=1`" preload="metadata" muted />
    <component :is="{ pdf: Presentation, video: Video, image: Image, link: Link, slides: LayoutPanelTop }[resource.kind]" v-else :size="40" />
  </div>
</template>
