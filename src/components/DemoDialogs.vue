<script setup lang="ts">
// Diálogos para entrar y salir de la demostración (los abre el menú lateral o la franja).
import { ShieldCheck } from 'lucide-vue-next'
import Modal from './Modal.vue'
import { useUi } from '@/stores/ui'
import { useDemo } from '@/composables/useDemo'

const ui = useUi()
const { busy, start, stop } = useDemo()
</script>

<template>
  <Modal v-if="ui.demoDialog === 'start'" title="Ver la demostración" @close="ui.demoDialog = null">
    <p>Abre Aula Digital con contenido de ejemplo, para ver cómo funciona todo:</p>
    <ul style="line-height: 1.8; margin: 4px 0 12px; padding-left: 22px">
      <li>2 clases armadas, con diapositivas, PDF, video y preguntas.</li>
      <li>2 clases ya dictadas, con sus resultados.</li>
      <li>Puede iniciar las clases, proyectar y responder con celulares de verdad.</li>
    </ul>
    <p class="notice notice-ok">
      <ShieldCheck :size="20" class="icon" />
      <span>Sus clases no se ven ni se modifican mientras tanto. <strong>Al salir, todo lo de la demostración se borra.</strong></span>
    </p>
    <template #footer>
      <button class="btn" @click="ui.demoDialog = null">Cancelar</button>
      <button class="btn btn-primary btn-lg" data-testid="demo-start" :disabled="busy" @click="start">Ver la demostración</button>
    </template>
  </Modal>

  <Modal v-if="ui.demoDialog === 'stop'" title="Salir de la demostración" @close="ui.demoDialog = null">
    <p>Se borrarán todas las clases, materiales, preguntas y resultados de la demostración.</p>
    <p class="notice notice-ok">
      <ShieldCheck :size="20" class="icon" />
      <span>Sus propias clases no se tocan: la aplicación queda tal como estaba antes de la demostración.</span>
    </p>
    <template #footer>
      <button class="btn" @click="ui.demoDialog = null">Seguir viendo</button>
      <button class="btn btn-primary btn-lg" data-testid="demo-confirm-exit" :disabled="busy" @click="stop">Salir y borrar la demostración</button>
    </template>
  </Modal>
</template>
