// «Probar con una clase de ejemplo»: arma (o abre) la clase de ejemplo que viene
// dentro de la aplicación y lleva al profesor al editor para que la inicie.
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'

export function useDemo() {
  const router = useRouter()
  const ui = useUi()
  const loading = ref(false)

  async function openDemo(opts: { replace?: boolean } = {}) {
    if (loading.value) return
    loading.value = true
    const r = await ui.attempt(() => api.loadDemo())
    loading.value = false
    if (!r) return
    ui.toast(
      r.created ? 'Clase de ejemplo lista. Pulse «Iniciar clase» para probarla.' : 'Esta es su clase de ejemplo.',
      'ok',
    )
    const to = `/clases/${r.classId}`
    if (opts.replace) await router.replace(to)
    else await router.push(to)
  }

  return { loading, openDemo }
}
