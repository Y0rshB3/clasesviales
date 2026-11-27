// Arrastrar y soltar archivos desde el Explorador de Windows.
// La vista activa puede ocuparse de los archivos; si no, van a la biblioteca.
import { onBeforeUnmount, onMounted, ref } from 'vue'

type Handler = (paths: string[]) => void | Promise<void>
const handlers: Handler[] = []
export const dropHint = ref<string | null>(null)

export function currentDropHandler(): Handler | null {
  return handlers[handlers.length - 1] ?? null
}

/** Registra un manejador mientras la vista está abierta. */
export function useDropTarget(handler: Handler, hint: () => string) {
  const wrapped: Handler = (p) => handler(p)
  onMounted(() => {
    handlers.push(wrapped)
    dropHint.value = hint()
  })
  onBeforeUnmount(() => {
    const i = handlers.indexOf(wrapped)
    if (i >= 0) handlers.splice(i, 1)
    dropHint.value = null
  })
  return { refreshHint: () => (dropHint.value = hint()) }
}
