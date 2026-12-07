<script setup lang="ts">
// Ventanas del actualizador: «Versión nueva» (qué trae y actualizar, con el avance de
// la descarga) y «Novedades» después de actualizar.
import { computed } from 'vue'
import { Download, PartyPopper, ShieldCheck } from 'lucide-vue-next'
import { useClassroom } from '@/stores/classroom'
import { progressLabel, progressPercent, useUpdates } from '@/composables/useUpdates'
import Modal from './Modal.vue'

const { state, install, closeWhatsNew } = useUpdates()
const classroom = useClassroom()
const percent = computed(() => progressPercent(state.progress))

function close() {
  if (!state.installing) state.dialog = false
}
</script>

<template>
  <Modal v-if="state.dialog && state.available" title="Versión nueva de Aula Digital" :closable="!state.installing" @close="close">
    <div class="col" data-testid="update-dialog">
      <p class="update-versions">
        Usted tiene la versión <strong>{{ state.currentVersion }}</strong>. La nueva es la <strong data-testid="update-new-version">{{ state.available.version }}</strong>.
      </p>
      <div v-if="state.available.notes" class="field">
        <span>Qué trae</span>
        <div class="card update-notes" data-testid="update-notes">{{ state.available.notes }}</div>
      </div>
      <p class="notice">
        <ShieldCheck :size="20" class="icon" />
        <span>
          Antes de actualizar se guarda una <strong>copia de seguridad</strong> de sus clases. Sus materiales, preguntas y normativa no se borran. Aula Digital
          se cierra y se vuelve a abrir sola (tarda uno o dos minutos).
        </span>
      </p>
      <p v-if="classroom.inProgress" class="notice notice-warn" data-testid="update-in-class">Termine la clase antes de actualizar.</p>
      <div v-if="state.installing" class="col" style="gap: 6px" data-testid="update-progress">
        <div class="update-bar" role="progressbar" :aria-valuenow="percent ?? undefined" aria-valuemin="0" aria-valuemax="100">
          <div class="update-bar-fill" :class="{ indeterminate: percent == null }" :style="percent != null ? { width: `${percent}%` } : {}" />
        </div>
        <span class="small subtle" data-testid="update-progress-text">
          <template v-if="state.progress?.installing">Instalando… Aula Digital se cerrará y se abrirá sola.</template>
          <template v-else>Descargando… {{ percent != null ? `${percent} %` : '' }} ({{ progressLabel(state.progress) }})</template>
        </span>
      </div>
    </div>
    <template #footer>
      <button v-if="!state.installing" class="btn" data-testid="update-later" @click="close">Después</button>
      <button class="btn btn-primary btn-lg" :disabled="state.installing || classroom.inProgress" data-testid="update-install" @click="install">
        <Download :size="20" /> {{ state.installing ? 'Actualizando…' : 'Actualizar ahora' }}
      </button>
    </template>
  </Modal>

  <Modal v-if="state.whatsNew" :title="`Aula Digital se actualizó a la versión ${state.whatsNew.version}`" @close="closeWhatsNew">
    <div class="col" data-testid="whats-new">
      <p class="row" style="gap: 10px"><PartyPopper :size="22" /> Listo: ya tiene la versión nueva. Sus clases y materiales siguen igual.</p>
      <div v-if="state.whatsNew.notes" class="field">
        <span>Novedades</span>
        <div class="card update-notes">{{ state.whatsNew.notes }}</div>
      </div>
    </div>
    <template #footer>
      <button class="btn btn-primary" data-testid="whats-new-ok" @click="closeWhatsNew">Entendido</button>
    </template>
  </Modal>
</template>

<style scoped>
.update-versions {
  margin: 0;
  font-size: 16px;
}
.update-notes {
  white-space: pre-wrap;
  max-height: 40vh;
  overflow: auto;
  font-size: 15px;
  line-height: 1.5;
}
.update-bar {
  height: 12px;
  border-radius: 999px;
  background: var(--border);
  overflow: hidden;
}
.update-bar-fill {
  height: 100%;
  background: var(--blue);
  border-radius: 999px;
  transition: width 0.3s ease;
}
.update-bar-fill.indeterminate {
  width: 35%;
  animation: update-slide 1.2s ease-in-out infinite;
}
@keyframes update-slide {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(300%);
  }
}
</style>
