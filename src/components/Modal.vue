<script setup lang="ts">
import { onBeforeUnmount, onMounted } from 'vue'
import { X } from 'lucide-vue-next'

// `closable` es true si no se indica (Vue tomaría un booleano ausente como false).
const props = withDefaults(defineProps<{ title: string; wide?: boolean; closable?: boolean }>(), { wide: false, closable: true })
const emit = defineEmits<{ close: [] }>()

// Ventanas abiertas, de abajo hacia arriba: Esc cierra solo la de encima.
const me = Symbol('modal')
const open = ((globalThis as { __aulaModals?: symbol[] }).__aulaModals ??= [])

function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape' || open[open.length - 1] !== me) return
  e.stopPropagation()
  if (props.closable) emit('close')
}
onMounted(() => {
  open.push(me)
  window.addEventListener('keydown', onKey)
})
onBeforeUnmount(() => {
  open.splice(open.indexOf(me), 1)
  window.removeEventListener('keydown', onKey)
})
</script>

<template>
  <Teleport to="body">
    <!-- No se cierra al hacer clic afuera: un clic de más no debe borrar lo que se escribió. -->
    <div class="modal-backdrop">
      <div class="modal" :class="{ 'modal-wide': wide }" role="dialog" aria-modal="true" :aria-label="title">
        <div class="modal-head">
          <h2>{{ title }}</h2>
          <span class="spacer" />
          <button v-if="closable" class="btn btn-ghost btn-icon" aria-label="Cerrar" data-testid="modal-close" @click="emit('close')">
            <X :size="22" />
          </button>
        </div>
        <div class="modal-body"><slot /></div>
        <div v-if="$slots.footer" class="modal-foot"><slot name="footer" /></div>
      </div>
    </div>
  </Teleport>
</template>
