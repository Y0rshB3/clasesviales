<script setup lang="ts">
// Una diapositiva creada en Aula Digital. Se dibuja igual en el proyector,
// en el editor y en las miniaturas (medidas relativas al contenedor).
//
// «Página original» de un PowerPoint: la página tal cual y, solo donde el profesor
// cambió un texto, un recorte del fondo sin textos (borra el texto original) con
// el texto nuevo encima. En el editor (`edit`), cada texto se toca y se escribe ahí mismo.
import { computed, nextTick, ref, watch } from 'vue'
import type { PublicSlide, SlideTextBox } from '../types'
import { platform } from '../platform'
import { bulletLines } from '../slides'
import PdfCanvas from './PdfCanvas.vue'

const props = defineProps<{
  slide: PublicSlide
  /** Editor: todos los cuadros de texto y el que se está escribiendo. */
  edit?: { boxes: SlideTextBox[]; active: string | null }
}>()
const emit = defineEmits<{ activate: [id: string | null]; change: [id: string, text: string] }>()
const body = computed(() => bulletLines(props.slide.body))
const left = computed(() => bulletLines(props.slide.left))
const right = computed(() => bulletLines(props.slide.right))

let counter = 0
const clipId = `sl-clip-${Math.random().toString(36).slice(2)}-${counter++}`
const aspect = computed(() => (props.slide.aspect > 0 ? props.slide.aspect : 16 / 9))
/** Textos que se dibujan encima: los cambiados y, en el editor, el que se está escribiendo. */
const drawn = computed<SlideTextBox[]>(() =>
  props.edit ? props.edit.boxes.filter((b) => b.text !== b.original || b.id === props.edit!.active) : props.slide.texts,
)
/** Rectángulo a borrar (un poco más grande; si está girado, el que lo contiene). */
function eraseRect(b: SlideTextBox) {
  const a = aspect.value
  const rad = (b.rot * Math.PI) / 180
  const w = b.w * a
  const h = b.h
  const bw = (Math.abs(w * Math.cos(rad)) + Math.abs(h * Math.sin(rad))) / a
  const bh = Math.abs(w * Math.sin(rad)) + Math.abs(h * Math.cos(rad))
  const cx = b.x + b.w / 2
  const cy = b.y + b.h / 2
  const m = 0.8
  return { x: (cx - bw / 2 - m) / 100, y: (cy - bh / 2 - m) / 100, w: (bw + 2 * m) / 100, h: (bh + 2 * m) / 100 }
}
function boxStyle(b: SlideTextBox) {
  const a = aspect.value
  return {
    left: `${b.x}%`,
    top: `${b.y}%`,
    width: `${b.w}%`,
    height: `${b.h}%`,
    transform: b.rot ? `rotate(${b.rot}deg)` : undefined,
    fontSize: `${b.size}cqh`,
    color: b.color,
    fontFamily: b.font ? `"${b.font}", "Segoe UI", Arial, sans-serif` : undefined,
    fontWeight: b.bold ? 700 : 400,
    fontStyle: b.italic ? 'italic' : undefined,
    textAlign: b.align as 'left' | 'center' | 'right' | 'justify',
    justifyContent: b.valign === 'middle' ? 'center' : b.valign === 'bottom' ? 'flex-end' : 'flex-start',
    // El relleno en % se mide sobre el ancho: arriba y abajo se pasan a esa escala.
    padding: `${b.pad[1] / a}% ${b.pad[2]}% ${b.pad[3] / a}% ${b.pad[0]}%`,
  }
}

// Escribir ahí mismo: el cuadro activo es editable.
const activeEl = ref<HTMLElement[] | HTMLElement | null>(null)
watch(
  () => props.edit?.active,
  async (id) => {
    if (!id) return
    await nextTick()
    const el = Array.isArray(activeEl.value) ? activeEl.value[0] : activeEl.value
    const box = props.edit?.boxes.find((b) => b.id === id)
    if (!el || !box) return
    el.innerText = box.text
    el.focus()
    const sel = window.getSelection()
    sel?.selectAllChildren(el)
    sel?.collapseToEnd()
  },
)
function onInput(id: string, e: Event) {
  emit('change', id, (e.target as HTMLElement).innerText.replace(/\n$/, ''))
}
</script>

<template>
  <div class="sl" :class="[`sl-${slide.theme}`, `sl-layout-${slide.layout}`]" data-testid="slide-view">
    <template v-if="slide.layout === 'page'">
      <div v-if="slide.aspect > 0 || edit" class="sl-page-wrap">
        <div class="sl-page" :style="{ aspectRatio: String(aspect), '--a': String(aspect) }" data-testid="slide-page">
          <PdfCanvas v-if="slide.pdfId" :resource-id="slide.pdfId" :page="slide.pdfPage" class="sl-layer" />
          <svg class="sl-defs" aria-hidden="true">
            <defs>
              <clipPath :id="clipId" clipPathUnits="objectBoundingBox">
                <rect v-for="b in drawn" :key="b.id" v-bind="{ x: eraseRect(b).x, y: eraseRect(b).y, width: eraseRect(b).w, height: eraseRect(b).h }" />
              </clipPath>
            </defs>
          </svg>
          <div v-if="slide.bgId && drawn.length" class="sl-layer" :style="{ clipPath: `url(#${clipId})` }" data-testid="slide-erase">
            <PdfCanvas :resource-id="slide.bgId" :page="slide.pdfPage" />
          </div>
          <template v-for="b in drawn" :key="b.id">
            <div
              v-if="edit && b.id === edit.active"
              ref="activeEl"
              class="sl-tbox sl-tbox--active"
              :style="boxStyle(b)"
              contenteditable="true"
              spellcheck="true"
              data-testid="slide-text-active"
              @input="onInput(b.id, $event)"
              @keydown.esc.prevent="emit('activate', null)"
            />
            <div v-else class="sl-tbox" :style="boxStyle(b)" data-testid="slide-text">{{ b.text }}</div>
          </template>
          <template v-if="edit">
            <button
              v-for="b in edit.boxes.filter((x) => x.id !== edit!.active)"
              :key="`hit-${b.id}`"
              class="sl-hit"
              :style="{ left: `${b.x}%`, top: `${b.y}%`, width: `${b.w}%`, height: `${b.h}%`, transform: b.rot ? `rotate(${b.rot}deg)` : undefined }"
              :aria-label="`Editar el texto: ${b.text.slice(0, 40)}`"
              data-testid="slide-text-hit"
              @click="emit('activate', b.id)"
            />
          </template>
        </div>
      </div>
      <PdfCanvas v-else-if="slide.pdfId" :resource-id="slide.pdfId" :page="slide.pdfPage" />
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
