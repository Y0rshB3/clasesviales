// Demostración: abre la aplicación con contenido de ejemplo en una base de datos
// aparte. Al salir, todo se borra y la aplicación vuelve a los datos del profesor.
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'

const busy = ref(false)

export function useDemo() {
  const router = useRouter()
  const ui = useUi()

  /** Vuelve a cargar todo: los datos cambiaron por completo. */
  async function reloadAll() {
    const s = await ui.loadSettings()
    await ui.loadDemo()
    ui.dataVersion++
    await router.replace(s.firstRunDone ? '/' : '/bienvenida')
  }

  async function start() {
    if (busy.value) return
    busy.value = true
    const r = await ui.attempt(() => api.demo.start())
    busy.value = false
    ui.demoDialog = null
    if (!r) return
    await reloadAll()
    ui.toast('Demostración abierta. Explore con tranquilidad: al salir, se borra todo.', 'ok')
  }

  async function stop() {
    if (busy.value) return
    busy.value = true
    const r = await ui.attempt(() => api.demo.stop())
    busy.value = false
    ui.demoDialog = null
    if (!r) return
    await reloadAll()
    ui.toast('Demostración borrada. La aplicación quedó como antes.', 'ok')
  }

  return { busy, start, stop }
}
