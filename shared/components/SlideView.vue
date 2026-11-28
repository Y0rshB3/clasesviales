<script setup lang="ts">
// Una diapositiva creada en Aula Digital. Se dibuja igual en el proyector,
// en el editor y en las miniaturas (medidas relativas al contenedor).
import { computed } from 'vue'
import type { PublicSlide } from '../types'
import { platform } from '../platform'
import { bulletLines } from '../slides'
import PdfCanvas from './PdfCanvas.vue'

const props = defineProps<{ slide: PublicSlide }>()
const body = computed(() => bulletLines(props.slide.body))
const left = computed(() => bulletLines(props.slide.left))
const right = computed(() => bulletLines(props.slide.right))
</script>

<template>
  <div class="sl" :class="[`sl-${slide.theme}`, `sl-layout-${slide.layout}`]" data-testid="slide-view">
    <template v-if="slide.layout === 'page'">
      <PdfCanvas v-if="slide.pdfId" :resource-id="slide.pdfId" :page="slide.pdfPage" />
    </template>

    <template v-else-if="slide.layout === 'title'">
      <div class="sl-cover">
        <span class="sl-accent" />
        <h1 class="sl-cover-title">{{ slide.title }}</h1>
        <p v-if="slide.body" class="sl-cover-sub">{{ slide.body }}</p>
      </div>
    </template>

    <template v-else-if="slide.layout === 'big_text'">
      <div class="sl-big">
        <h1 class="sl-big-title">{{ slide.title }}</h1>
        <p v-if="slide.body" class="sl-big-sub">{{ slide.body }}</p>
      </div>
    </template>

    <template v-else>
      <h1 class="sl-title">{{ slide.title }}</h1>
      <div v-if="slide.layout === 'bullets'" class="sl-content">
        <ul class="sl-list">
          <li v-for="(l, i) in body" :key="i">{{ l }}</li>
        </ul>
      </div>
      <div v-else-if="slide.layout === 'image_text'" class="sl-content sl-two">
        <div class="sl-image">
          <img v-if="slide.imageId" :src="platform.resourceUrl(slide.imageId)" alt="" />
          <span v-else class="sl-image-empty">Imagen</span>
        </div>
        <ul class="sl-list">
          <li v-for="(l, i) in body" :key="i">{{ l }}</li>
        </ul>
      </div>
      <div v-else-if="slide.layout === 'compare'" class="sl-content sl-two">
        <div class="sl-col">
          <h2 v-if="slide.leftTitle" class="sl-col-title">{{ slide.leftTitle }}</h2>
          <ul class="sl-list sl-list-sm">
            <li v-for="(l, i) in left" :key="i">{{ l }}</li>
          </ul>
        </div>
        <div class="sl-col">
          <h2 v-if="slide.rightTitle" class="sl-col-title">{{ slide.rightTitle }}</h2>
          <ul class="sl-list sl-list-sm">
            <li v-for="(l, i) in right" :key="i">{{ l }}</li>
          </ul>
        </div>
      </div>
    </template>
  </div>
</template>
