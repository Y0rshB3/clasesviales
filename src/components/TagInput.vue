<script setup lang="ts">
// Temas de un material: se escriben (Enter o coma para agregar) o se eligen de los
// que ya se usan. Se comparan sin mayúsculas ni tildes, como en el núcleo.
import { computed, ref } from 'vue'
import { X } from 'lucide-vue-next'
import { addTags, tagKey } from '@/lib/tags'

const props = defineProps<{ modelValue: string[]; suggestions?: string[] }>()
const emit = defineEmits<{ 'update:modelValue': [tags: string[]] }>()
const draft = ref('')

function add(raw = draft.value) {
  emit('update:modelValue', addTags(props.modelValue, raw, props.suggestions ?? []))
  draft.value = ''
}
function remove(i: number) {
  emit('update:modelValue', props.modelValue.filter((_, j) => j !== i))
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Enter' || e.key === ',') {
    e.preventDefault()
    add()
  } else if (e.key === 'Backspace' && !draft.value && props.modelValue.length) {
    remove(props.modelValue.length - 1)
  }
}
const available = computed(() =>
  (props.suggestions ?? []).filter((s) => !props.modelValue.some((t) => tagKey(t) === tagKey(s)) && tagKey(s).includes(tagKey(draft.value.trim()))),
)
</script>

<template>
  <div class="tag-input">
    <div class="tag-box">
      <span v-for="(t, i) in modelValue" :key="t" class="tag-chip" data-testid="tag-chip">
        {{ t }}
        <button type="button" :aria-label="`Quitar el tema ${t}`" @click="remove(i)"><X :size="14" /></button>
      </span>
      <input
        v-model="draft"
        class="tag-field"
        :placeholder="modelValue.length ? 'Otro tema…' : 'Escriba un tema y pulse Enter (ej.: Señales, Técnica 1)'"
        aria-label="Nuevo tema"
        data-testid="tag-input"
        @keydown="onKey"
        @blur="draft.trim() && add()"
      />
    </div>
    <div v-if="available.length" class="row" style="gap: 6px; flex-wrap: wrap">
      <span class="subtle small">Temas que ya usa:</span>
      <button v-for="s in available.slice(0, 20)" :key="s" type="button" class="chip" data-testid="tag-suggestion" @click="add(s)">+ {{ s }}</button>
    </div>
  </div>
</template>

<style scoped>
.tag-input {
  display: grid;
  gap: 8px;
}
.tag-box {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
  border: 1px solid var(--border-strong);
  border-radius: 10px;
  padding: 6px 8px;
  background: var(--surface);
  min-height: 44px;
}
.tag-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  background: var(--blue-50);
  color: var(--blue);
  border-radius: 999px;
  padding: 3px 6px 3px 12px;
  font-weight: 600;
  font-size: 14px;
}
.tag-chip button {
  border: 0;
  background: none;
  color: inherit;
  cursor: pointer;
  display: grid;
  place-items: center;
  padding: 2px;
  border-radius: 50%;
}
.tag-field {
  flex: 1 1 160px;
  border: 0;
  outline: none;
  font: inherit;
  background: transparent;
  color: var(--text);
  min-width: 120px;
  padding: 4px;
}
</style>
