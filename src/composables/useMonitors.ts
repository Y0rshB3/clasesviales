// Pantallas conectadas, siempre al día: el núcleo avisa cuando se conecta o
// desconecta una, o cuando el profesor arrastra Mi pantalla a otra.
import { computed, onMounted, ref } from 'vue'
import type { MonitorInfo } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useClassroom } from '@/stores/classroom'

export function useMonitors() {
  const ui = useUi()
  const cr = useClassroom()
  const loaded = ref<MonitorInfo[]>([])
  const monitors = computed<MonitorInfo[]>(() => (cr.view?.monitors?.length ? cr.view.monitors : loaded.value))
  /** Pantallas donde se puede proyectar (todas menos Mi pantalla). */
  const projectors = computed(() => monitors.value.filter((m) => !m.isMainWindow))

  async function refresh() {
    loaded.value = (await ui.attempt(() => api.projection.monitors())) ?? loaded.value
  }
  onMounted(refresh)

  /** Dónde se abrirá el proyector si no se elige otra: la habitual, o la primera que no es Mi pantalla. */
  const target = computed(() => {
    const pref = ui.settings?.preferredMonitor
    return projectors.value.find((m) => m.id === pref) ?? projectors.value[0] ?? null
  })

  return { monitors, projectors, target, refresh }
}

/** «Proyector del aula (Pantalla 2 · 1920×1080)», o solo el nombre de Windows si no tiene apodo. */
export function monitorLabel(m: MonitorInfo): string {
  return m.nickname ? `${m.nickname} (${m.name})` : m.name
}
