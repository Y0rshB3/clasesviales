<script setup lang="ts">
import { useUi } from '@/stores/ui'
const ui = useUi()
</script>

<template>
  <div class="toasts" aria-live="polite">
    <div v-for="t in ui.toasts" :key="t.id" class="toast" :class="`toast-${t.kind}`" role="status">
      <span class="spacer">{{ t.text }}</span>
      <button v-if="t.action" class="btn btn-sm" @click="t.action.run(); ui.dismiss(t.id)">{{ t.action.label }}</button>
      <button class="btn btn-sm" aria-label="Cerrar aviso" @click="ui.dismiss(t.id)">✕</button>
    </div>
  </div>
</template>
