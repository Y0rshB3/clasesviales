<script setup lang="ts">
// Ayuda → «Versión y actualizaciones».
import { RefreshCw } from 'lucide-vue-next'
import { useUpdates } from '@/composables/useUpdates'
import { useUi } from '@/stores/ui'

const ui = useUi()
const { state, check } = useUpdates()

async function setAuto(on: boolean) {
  await ui.attempt(() => ui.updateSettings({ checkUpdates: on }))
}
</script>

<template>
  <section class="card col" data-testid="help-updates">
    <div class="row">
      <RefreshCw :size="26" color="var(--blue)" style="flex: 0 0 auto" />
      <h2 class="spacer">Versión y actualizaciones</h2>
      <span class="badge" data-testid="app-version">Versión {{ state.currentVersion || '…' }}</span>
    </div>
    <p class="muted" style="margin: 0">
      Cuando sale una versión nueva, Aula Digital le avisa y usted decide cuándo actualizar. Sus clases, materiales y preguntas se conservan: antes de
      actualizar se guarda una copia de seguridad.
    </p>
    <div class="row" style="flex-wrap: wrap">
      <button class="btn" :disabled="state.checking || state.installing" data-testid="update-check" @click="check(true)">
        <RefreshCw :size="18" /> {{ state.checking ? 'Buscando…' : 'Buscar actualizaciones' }}
      </button>
      <template v-if="state.available">
        <span data-testid="update-found">Hay una versión nueva: <strong>{{ state.available.version }}</strong></span>
        <button class="btn btn-primary" data-testid="update-open-help" @click="state.dialog = true">Ver qué trae y actualizar</button>
      </template>
      <span v-else-if="state.upToDate" class="badge badge-ok" data-testid="update-up-to-date">Tiene la versión más reciente</span>
    </div>
    <label class="check">
      <input type="checkbox" :checked="ui.settings?.checkUpdates ?? true" data-testid="update-auto" @change="setAuto(($event.target as HTMLInputElement).checked)" />
      Avisarme de versiones nuevas al abrir Aula Digital (si hay Internet)
    </label>
    <p v-if="state.currentVersion && !state.enabled" class="hint" style="margin: 0">Esta copia de Aula Digital no busca versiones nuevas.</p>
  </section>
</template>
