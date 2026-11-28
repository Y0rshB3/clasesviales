// Capa de plataforma: el único lugar que habla con el núcleo.
//  - "tauri": aplicación de escritorio (Windows).
//  - "bridge": puente de pruebas (navegador + aula-bridge), para Playwright y capturas.
import type { ApiError } from './types'

export interface FileFilter {
  name: string
  extensions: string[]
}

export class PlatformError extends Error {
  code: string
  constructor(e: ApiError) {
    super(e.message)
    this.code = e.code
  }
}

export interface Platform {
  kind: 'tauri' | 'bridge'
  invoke<T>(cmd: string, args?: object): Promise<T>
  invokeAudience<T>(cmd: string, args?: object): Promise<T>
  /** Recibe el estado de esta ventana (privado o público) por su canal propio. */
  subscribe(role: 'main' | 'audience', cb: (payload: unknown) => void): Promise<void>
  resourceUrl(id: string): string
  pickFiles(filters: FileFilter[], multiple?: boolean): Promise<string[]>
  pickSavePath(defaultName: string, filters: FileFilter[]): Promise<string | null>
  pickOpenPath(filters: FileFilter[]): Promise<string | null>
  openExternal(url: string): Promise<void>
  onFileDrop(onDrop: (paths: string[]) => void, onHover: (over: boolean) => void): Promise<() => void>
}

function toError(e: unknown): PlatformError {
  if (e && typeof e === 'object' && 'message' in e && 'code' in e) return new PlatformError(e as ApiError)
  if (typeof e === 'string') return new PlatformError({ code: 'error', message: e })
  return new PlatformError({ code: 'error', message: 'Ocurrió un problema inesperado. Inténtelo de nuevo.' })
}

// ---------------------------------------------------------------------------
// Tauri
// ---------------------------------------------------------------------------

const tauri: Platform = {
  kind: 'tauri',
  async invoke<T>(cmd: string, args: object = {}) {
    const { invoke } = await import('@tauri-apps/api/core')
    try {
      return await invoke<T>('api', { cmd, args })
    } catch (e) {
      throw toError(e)
    }
  },
  async invokeAudience<T>(cmd: string, args: object = {}) {
    const { invoke } = await import('@tauri-apps/api/core')
    try {
      return await invoke<T>('audience', { cmd, args })
    } catch (e) {
      throw toError(e)
    }
  },
  async subscribe(_role, cb) {
    const { invoke, Channel } = await import('@tauri-apps/api/core')
    const ch = new Channel<unknown>()
    ch.onmessage = cb
    await invoke('subscribe', { channel: ch })
  },
  resourceUrl(id: string) {
    // http://aula.localhost/<id> en Windows, aula://localhost/<id> en otros sistemas.
    const isWindows = navigator.userAgent.includes('Windows')
    return isWindows ? `http://aula.localhost/${encodeURIComponent(id)}` : `aula://localhost/${encodeURIComponent(id)}`
  },
  async pickFiles(filters, multiple = true) {
    const { open } = await import('@tauri-apps/plugin-dialog')
    const r = await open({ multiple, filters, directory: false })
    if (!r) return []
    return Array.isArray(r) ? r : [r]
  },
  async pickSavePath(defaultName, filters) {
    const { save } = await import('@tauri-apps/plugin-dialog')
    return (await save({ defaultPath: defaultName, filters })) ?? null
  },
  async pickOpenPath(filters) {
    const { open } = await import('@tauri-apps/plugin-dialog')
    const r = await open({ multiple: false, filters, directory: false })
    return typeof r === 'string' ? r : null
  },
  async openExternal(url) {
    const { openUrl } = await import('@tauri-apps/plugin-opener')
    await openUrl(url)
  },
  async onFileDrop(onDrop, onHover) {
    const { getCurrentWebview } = await import('@tauri-apps/api/webview')
    return getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload
      if (p.type === 'enter' || p.type === 'over') onHover(true)
      else if (p.type === 'leave') onHover(false)
      else if (p.type === 'drop') {
        onHover(false)
        onDrop(p.paths)
      }
    })
  },
}

// ---------------------------------------------------------------------------
// Puente de pruebas
// ---------------------------------------------------------------------------

interface TestHooks {
  pickFiles?: () => string[]
  savePath?: string
  openPath?: string
  opened?: string[]
}

function hooks(): TestHooks {
  const w = window as unknown as { __AULA_TEST__?: TestHooks }
  w.__AULA_TEST__ ??= {}
  return w.__AULA_TEST__
}

async function post<T>(url: string, cmd: string, args: object): Promise<T> {
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ cmd, args }),
  })
  const body = await res.json()
  if (!res.ok) throw toError(body)
  return body as T
}

const bridge: Platform = {
  kind: 'bridge',
  invoke: (cmd, args = {}) => post('/api/invoke', cmd, args),
  invokeAudience: (cmd, args = {}) => post('/api/audience', cmd, args),
  async subscribe(role, cb) {
    const connect = () => {
      const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/events?role=${role}`)
      ws.onopen = async () => {
        // Estado inicial, igual que en Tauri al suscribirse.
        cb(role === 'main' ? await bridge.invoke('classroom.state') : await bridge.invokeAudience('audience.snapshot'))
      }
      ws.onmessage = (ev) => cb(JSON.parse(ev.data).payload)
      ws.onclose = () => setTimeout(connect, 500)
    }
    connect()
  },
  resourceUrl: (id) => `/resource/${encodeURIComponent(id)}`,
  async pickFiles() {
    const h = hooks()
    if (h.pickFiles) return h.pickFiles()
    const p = window.prompt('Ruta del archivo (modo de prueba):')
    return p ? [p] : []
  },
  async pickSavePath(defaultName) {
    return hooks().savePath ?? window.prompt('Guardar como (modo de prueba):', defaultName)
  },
  async pickOpenPath() {
    return hooks().openPath ?? window.prompt('Abrir archivo (modo de prueba):')
  },
  async openExternal(url) {
    hooks().opened = [...(hooks().opened ?? []), url]
  },
  async onFileDrop() {
    return () => {}
  },
}

export const platform: Platform = import.meta.env.VITE_PLATFORM === 'bridge' ? bridge : tauri
