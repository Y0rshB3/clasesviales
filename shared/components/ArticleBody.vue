<script setup lang="ts">
// Texto de un artículo como en los códigos de consulta: primero cómo se actualizó,
// luego el texto y los numerales y parágrafos en bloques.
import { computed } from 'vue'
import { lawParts, modificationLines } from '../lawFormat'

const props = defineProps<{ text: string; modifications?: string | string[]; collapsed?: boolean; limit?: number }>()
const parts = computed(() => lawParts(props.text))
const notes = computed(() => modificationLines(props.modifications))
const shown = computed(() => (props.collapsed ? parts.value.blocks.slice(0, props.limit ?? 2) : parts.value.blocks))
const hidden = computed(() => parts.value.blocks.length - shown.value.length)
defineExpose({ hidden })
</script>

<template>
  <div class="law-body">
    <p v-for="(n, i) in notes" :key="`n${i}`" class="law-note" data-testid="law-note">{{ n }}</p>
    <p v-for="(t, i) in parts.intro" :key="`i${i}`" class="law-intro">{{ t }}</p>
    <div v-for="(b, i) in shown" :key="`b${i}`" class="law-block" :class="`law-block--${b.kind}`" :data-testid="`law-${b.kind}`">{{ b.text }}</div>
    <p v-if="collapsed && hidden > 0" class="law-more">… y {{ hidden === 1 ? '1 parte más' : `${hidden} partes más` }}</p>
  </div>
</template>

<style scoped>
.law-body {
  display: grid;
  gap: 0.55em;
}
.law-note {
  margin: 0;
  padding: 0.45em 0.8em;
  border-radius: 0.5em;
  background: rgba(234, 88, 12, 0.13);
  color: inherit;
  font-size: 0.92em;
  border-left: 4px solid #ea580c;
}
.law-intro {
  margin: 0;
  white-space: pre-wrap;
}
.law-block {
  white-space: pre-wrap;
  padding: 0.55em 0.9em;
  border-radius: 0.5em;
}
.law-block--item {
  background: rgba(234, 179, 8, 0.14);
  border-left: 4px solid #eab308;
}
.law-block--paragraph {
  background: rgba(147, 51, 234, 0.12);
  border-left: 4px solid #a855f7;
}
.law-block--text {
  padding-left: 0;
  padding-right: 0;
}
.law-more {
  margin: 0;
  opacity: 0.7;
  font-size: 0.92em;
}
</style>
