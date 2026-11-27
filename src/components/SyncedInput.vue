<script setup lang="ts">
// Campo de texto con guardado automático que nunca pierde lo que se está escribiendo:
// mientras tiene el foco, los datos que llegan del núcleo no lo sobrescriben.
//  - sin `debounce`: guarda al confirmar (Enter o al salir del campo);
//  - con `debounce`: guarda mientras se escribe, tras una pausa.
import { onBeforeUnmount, ref, watch } from 'vue'

const props = defineProps<{ modelValue: string; multiline?: boolean; debounce?: number }>()
const emit = defineEmits<{ save: [value: string] }>()

const local = ref(props.modelValue)
const focused = ref(false)
let timer: number | undefined
let lastSaved = props.modelValue

watch(
  () => props.modelValue,
  (v) => {
    lastSaved = v
    if (!focused.value) local.value = v
  },
)

function save() {
  window.clearTimeout(timer)
  if (local.value !== lastSaved) {
    lastSaved = local.value
    emit('save', local.value)
  }
}

function onInput() {
  if (props.debounce) {
    window.clearTimeout(timer)
    timer = window.setTimeout(save, props.debounce)
  }
}

function onBlur() {
  focused.value = false
  save()
}

onBeforeUnmount(save)
</script>

<template>
  <textarea
    v-if="multiline"
    v-model="local"
    @focus="focused = true"
    @blur="onBlur"
    @input="onInput"
  />
  <input
    v-else
    v-model="local"
    @focus="focused = true"
    @blur="onBlur"
    @input="onInput"
    @change="save"
    @keydown.enter="save"
  />
</template>
