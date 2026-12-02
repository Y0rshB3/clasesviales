/// <reference types="vite/client" />
interface ImportMetaEnv {
  readonly VITE_PLATFORM?: 'bridge' | 'tauri'
  /** A dónde se envían las sugerencias del profesor (se fija al compilar el instalador; no va en el repositorio). */
  readonly VITE_SUGERENCIAS_CORREO?: string
  readonly VITE_SUGERENCIAS_WHATSAPP?: string
}
interface ImportMeta {
  readonly env: ImportMetaEnv
}
declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<object, object, unknown>
  export default component
}
