import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { Settings } from '@shared/types'
import { api } from '@/services/api'

export interface Toast {
  id: number
  text: string
  kind: 'info' | 'ok' | 'error'
  action?: { label: string; run: () => void | Promise<void> }
}

let nextId = 1

export const useUi = defineStore('ui', () => {
  const toasts = ref<Toast[]>([])
  const settings = ref<Settings | null>(null)
  /** La aplicación está mostrando la demostración (no los datos del profesor). */
  const demoActive = ref(false)
  /** Diálogo de la demostración abierto: para entrar o para salir. */
  const demoDialog = ref<'start' | 'stop' | null>(null)
  /** Cambia al entrar o salir de la demostración: las pantallas se vuelven a cargar. */
  const dataVersion = ref(0)

  function toast(text: string, kind: Toast['kind'] = 'info', action?: Toast['action'], ms = 5000): number {
    const id = nextId++
    toasts.value.push({ id, text, kind, action })
    // Como máximo 3 avisos a la vez: no deben tapar el contenido.
    if (toasts.value.length > 3) toasts.value = toasts.value.slice(-3)
    const duration = action ? Math.max(ms, 7000) : kind === 'ok' && ms === 5000 ? 3500 : ms
    window.setTimeout(() => dismiss(id), duration)
    return id
  }
  function dismiss(id: number) {
    toasts.value = toasts.value.filter((t) => t.id !== id)
  }
  function error(e: unknown) {
    const msg = e instanceof Error ? e.message : String(e)
    toast(msg, 'error', undefined, 7000)
  }
  /** Ejecuta una acción mostrando el error (si lo hay) de forma amable. */
  async function attempt<R>(fn: () => Promise<R>): Promise<R | undefined> {
    try {
      return await fn()
    } catch (e) {
      error(e)
      return undefined
    }
  }

  function applyTheme(theme: string) {
    const dark = theme === 'dark' || (theme === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches)
    document.documentElement.dataset.theme = dark ? 'dark' : 'light'
  }

  async function loadSettings() {
    settings.value = await api.settings.get()
    applyTheme(settings.value.theme)
    return settings.value
  }
  async function loadDemo() {
    demoActive.value = (await api.demo.status()).active
    return demoActive.value
  }
  async function updateSettings(patch: Partial<Settings>) {
    const s = await api.settings.update(patch)
    settings.value = s
    applyTheme(s.theme)
    return s
  }

  return { toasts, settings, demoActive, demoDialog, dataVersion, toast, dismiss, error, attempt, loadSettings, loadDemo, updateSettings, applyTheme }
})
