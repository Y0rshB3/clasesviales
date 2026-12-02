<script setup lang="ts">
import { ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { Monitor, Play, TriangleAlert } from 'lucide-vue-next'
import { api } from '@/services/api'
import { monitorLabel, useMonitors } from '@/composables/useMonitors'
import { useUi } from '@/stores/ui'
import Modal from './Modal.vue'

const props = defineProps<{ classId: string; rehearsal?: boolean }>()
const emit = defineEmits<{ close: [] }>()
const router = useRouter()
const ui = useUi()

const group = ref('')
const { projectors } = useMonitors()
const monitorId = ref<string | null>(null)
const busy = ref(false)

// Elige la pantalla habitual en cuanto se conoce la lista (y si se conecta el proyector después).
let chose = false
watch(
  projectors,
  (list) => {
    const still = list.some((m) => m.id === monitorId.value)
    if (chose && still) return
    const pref = ui.settings?.preferredMonitor
    monitorId.value = list.find((m) => m.id === pref)?.id ?? list[0]?.id ?? null
    chose = list.length > 0
  },
  { immediate: true },
)

async function start(rehearsal: boolean) {
  busy.value = true
  try {
    await api.classroom.start(props.classId, group.value, rehearsal)
    if (!rehearsal && monitorId.value) {
      await api.projection.open(monitorId.value).catch((e) => ui.error(e))
    }
    emit('close')
    router.push('/en-clase')
  } catch (e) {
    const msg = e instanceof Error ? e.message : ''
    if (msg.includes('en curso')) {
      ui.toast(msg, 'error', { label: 'Ir a la clase en curso', run: () => void router.push('/en-clase') })
    } else ui.error(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal :title="rehearsal ? 'Ensayar la clase' : 'Iniciar clase'" @close="emit('close')">
    <template v-if="!rehearsal">
      <label class="field">
        <span>Grupo (opcional)</span>
        <input v-model="group" class="input" placeholder="Ej.: Grupo mañana" data-testid="group-label" />
        <span class="hint">Sirve para encontrar después los resultados de este grupo.</span>
      </label>
      <div class="field">
        <span>¿Dónde lo verán los alumnos?</span>
        <label v-for="m in projectors" :key="m.id" class="check card" style="padding: 12px">
          <input v-model="monitorId" type="radio" :value="m.id" />
          <Monitor :size="20" /> {{ monitorLabel(m) }}
        </label>
        <label class="check card" style="padding: 12px">
          <input v-model="monitorId" type="radio" :value="null" />
          Sin proyector por ahora (podrá proyectar después)
        </label>
        <div v-if="!projectors.length" class="notice notice-warn">
          <TriangleAlert :size="20" class="icon" />
          <span>
            Solo se detecta una pantalla. Conecte el proyector y pulse <span class="kbd">Windows</span> + <span class="kbd">P</span> →
            «Extender». Si elige «Duplicar», los alumnos verían también Mi pantalla.
          </span>
        </div>
      </div>
      <p class="hint">El proyector empieza en la pantalla de espera; nada se muestra hasta que usted lo decida.</p>
    </template>
    <p v-else>
      Recorra la clase en esta pantalla, sin proyector y sin guardar resultados. Ideal para comprobar que todo está en orden.
    </p>
    <template #footer>
      <button v-if="!rehearsal" class="btn" :disabled="busy" @click="start(true)">Ensayar sin proyector</button>
      <button class="btn btn-primary btn-lg" :disabled="busy" data-testid="confirm-start" @click="start(!!rehearsal)">
        <Play :size="20" /> {{ rehearsal ? 'Empezar ensayo' : 'Iniciar clase' }}
      </button>
    </template>
  </Modal>
</template>
