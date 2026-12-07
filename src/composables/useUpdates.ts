// Versiones nuevas de Aula Digital: se buscan al abrir la aplicación (si el profesor
// lo permite y hay Internet) o con «Buscar actualizaciones» en Ayuda. Nunca se instala
// sola: el profesor decide cuándo, y nunca durante una clase.
import { reactive } from 'vue'
import type { UpdateInfo, UpdateProgress } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'

const state = reactive({
  currentVersion: '',
  enabled: false,
  available: null as UpdateInfo | null,
  checking: false,
  /** Ya se buscó y no hay nada nuevo (para «Tiene la versión más reciente»). */
  upToDate: false,
  /** El profesor eligió «Después» en el aviso. */
  dismissed: false,
  dialog: false,
  installing: false,
  progress: null as UpdateProgress | null,
  /** Novedades de la versión recién instalada. */
  whatsNew: null as { version: string; notes: string } | null,
})

let autoChecked = false

export function useUpdates() {
  const ui = useUi()

  async function loadVersion() {
    const v = await api.update.version()
    state.currentVersion = v.currentVersion
    state.enabled = v.enabled
    const s = ui.settings
    if (s?.whatsNewVersion) {
      // Se muestran una vez, si la versión nueva quedó instalada.
      if (s.whatsNewVersion === v.currentVersion) state.whatsNew = { version: s.whatsNewVersion, notes: s.whatsNew }
      else await ui.updateSettings({ whatsNewVersion: '', whatsNew: '' }).catch(() => {})
    }
  }

  async function check(manual: boolean) {
    if (state.checking) return
    state.checking = true
    try {
      const r = await api.update.check()
      state.currentVersion = r.currentVersion
      state.enabled = r.enabled
      state.available = r.available
      state.upToDate = r.enabled && !r.available
      if (r.available) state.dismissed = false
      if (manual && !r.enabled) ui.toast('Esta copia de Aula Digital no busca versiones nuevas.', 'info')
    } catch (e) {
      // Al abrir la aplicación, sin Internet no se molesta al profesor.
      if (manual) ui.error(e)
    } finally {
      state.checking = false
    }
  }

  /** Al abrir la aplicación, una sola vez y con un momento de espera. */
  function autoCheck(delayMs = 6000) {
    if (autoChecked || !ui.settings?.checkUpdates) return
    autoChecked = true
    window.setTimeout(() => check(false), delayMs)
  }

  async function install() {
    if (state.installing) return
    state.installing = true
    state.progress = { downloaded: 0, total: null, installing: false }
    const timer = window.setInterval(async () => {
      const p = await api.update.progress().catch(() => null)
      if (p) state.progress = p
    }, 400)
    try {
      await api.update.install()
      state.progress = { ...(state.progress ?? { downloaded: 0, total: null }), installing: true }
    } catch (e) {
      ui.error(e)
      state.installing = false
      state.progress = null
    } finally {
      window.clearInterval(timer)
    }
  }

  async function closeWhatsNew() {
    state.whatsNew = null
    await ui.updateSettings({ whatsNewVersion: '', whatsNew: '' }).catch(() => {})
  }

  return { state, loadVersion, check, autoCheck, install, closeWhatsNew }
}

/** «12,5 de 40 MB». */
export function progressLabel(p: UpdateProgress | null): string {
  if (!p) return ''
  const mb = (n: number) => (n / 1_000_000).toLocaleString('es-CO', { maximumFractionDigits: 1 })
  return p.total ? `${mb(p.downloaded)} de ${mb(p.total)} MB` : `${mb(p.downloaded)} MB`
}

export function progressPercent(p: UpdateProgress | null): number | null {
  if (!p?.total) return null
  return Math.min(100, Math.round((p.downloaded / p.total) * 100))
}
