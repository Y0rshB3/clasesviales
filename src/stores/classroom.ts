// Estado de la clase en curso tal como lo envía el núcleo (copia de solo lectura).
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { platform } from '@shared/platform'
import type { PrivateView } from '@shared/types'

export const useClassroom = defineStore('classroom', () => {
  const view = ref<PrivateView | null>(null)
  const now = ref(Date.now())
  let subscribed = false
  let clockOffset = 0

  async function subscribe() {
    if (subscribed) return
    subscribed = true
    await platform.subscribe('main', (v) => {
      const pv = v as PrivateView
      clockOffset = pv.nowMs - Date.now()
      view.value = pv
    })
    window.setInterval(() => (now.value = Date.now() + clockOffset), 500)
  }

  const session = computed(() => view.value?.session ?? null)
  const live = computed(() => view.value?.live ?? null)
  const inProgress = computed(() => !!session.value)

  const currentStop = computed(() => {
    const s = session.value
    return s ? s.stops[s.stopIndex] ?? null : null
  })
  const currentBlock = computed(() => {
    const s = session.value
    const stop = currentStop.value
    return s && stop ? s.class.blocks[stop.block] ?? null : null
  })
  const currentItem = computed(() => {
    const b = currentBlock.value
    const stop = currentStop.value
    return b && stop && stop.item !== null ? b.items[stop.item] ?? null : null
  })

  return { view, now, session, live, inProgress, currentStop, currentBlock, currentItem, subscribe }
})
