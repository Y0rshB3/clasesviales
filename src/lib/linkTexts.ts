// Textos de los enlaces (páginas web y videos en línea) y del navegador de la clase.
// Qué es cada enlace y dónde se ve lo decide el núcleo (`LinkInfo`, `BrowserView`);
// aquí solo se convierte en frases para el profesor. Vive en `src/`: nada de esto
// llega a la pantalla de alumnos.
import type { BrowserFailure, BrowserView, LinkInfo, LinkMode } from '@shared/types'

/** Explicación al agregar un enlace. `browser`: hay navegador de la clase. */
export function linkIntro(browser: boolean): string {
  return browser
    ? 'Pegue la dirección de un video o de una página web. Los videos (YouTube, Vimeo, Facebook, TikTok, Instagram…) y las páginas web se ven dentro de Aula Digital, en la pantalla de alumnos, y usted los maneja desde Mi pantalla. Necesitan Internet durante la clase. Si tiene permiso para guardar el video, es más seguro descargarlo y agregarlo como archivo.'
    : 'Los videos de YouTube y Vimeo (y los enlaces a archivos .mp4 o .webm) se ven dentro de Aula Digital, en el proyector, y se controlan desde Mi pantalla. Otras páginas se abren en el navegador. Todos necesitan Internet durante la clase; si tiene permiso para guardar el video, es más seguro descargarlo y agregarlo como archivo MP4.'
}

/** «Cómo abrirlo», en el orden en que se ofrece. */
export const linkModes: { value: LinkMode; label: string }[] = [
  { value: 'auto', label: 'Automático' },
  { value: 'video', label: 'Como video (solo el video)' },
  { value: 'page', label: 'Como página web' },
  { value: 'external', label: 'Fuera de la aplicación (otro navegador)' },
]

/** ¿Es un video (incrustado o de otra plataforma)? */
export function linkIsVideo(info: LinkInfo): boolean {
  return info.target === 'embed' || info.target === 'browser_video' || (info.target === 'external' && (!!info.provider || !!info.videoSite))
}

/**
 * ¿Se ve dentro de la aplicación? `browser`: hay navegador de la clase ahora
 * (`Resource.linkInfo` supone que sí; `links.inspect` y la clase ya lo saben).
 */
export function linkInApp(info: LinkInfo, browser: boolean): boolean {
  return info.target === 'embed' || (browser && info.target !== 'external')
}

/** Pista bajo la dirección, en el diálogo (con lo que responde `links.inspect`). */
export function linkHint(info: LinkInfo): string {
  switch (info.target) {
    case 'embed':
      return `${info.label}: se verá dentro de la aplicación.`
    case 'browser_video':
    case 'page':
      return `${info.label}: se verá en la pantalla de alumnos.`
    default:
      return `${info.label}: se abrirá fuera de la aplicación, en otro navegador.`
  }
}

/** Etiqueta de la tarjeta en Materiales. */
export function linkBadge(info: LinkInfo, browser: boolean): string {
  return linkInApp(info, browser) ? `${info.label} · se ve en la app` : `${info.label} · se abre en otro navegador`
}

/** Renglón del enlace en el editor de la clase. */
export function linkMeta(info: LinkInfo | null, browser: boolean): string {
  if (!info) return 'Enlace en línea · necesita Internet'
  return linkInApp(info, browser) ? `${info.label} · se ve dentro de la app · necesita Internet` : `${info.label} · se abre en otro navegador · necesita Internet`
}

// ---------------------------------------------------------------------------
// En clase
// ---------------------------------------------------------------------------

/**
 * En qué está la página del navegador de la clase:
 *  - `closed`: no hay nada abierto;
 *  - `failed`: no abrió (sin Internet, dirección equivocada, se cerró sola…);
 *  - `shown`: el profesor pidió mostrarla a los alumnos;
 *  - `private`: «solo para mí»;
 *  - `kept`: sigue abierta, pero nadie la ve (por ejemplo, se cerró el proyector).
 */
export type PageState = 'closed' | 'failed' | 'shown' | 'private' | 'kept'

export function pageState(b: BrowserView | null): PageState {
  if (!b) return 'closed'
  if (b.error) return 'failed'
  if (b.shown) return 'shown'
  return b.place === 'private' ? 'private' : 'kept'
}

export const browserTexts = {
  show: 'Mostrar a los alumnos',
  onlyMe: 'Ver solo yo',
  external: 'Abrir en otro navegador',
  close: 'Cerrar la página',
  bring: 'Traer a mi pantalla',
  backToContent: 'Volver al contenido',
  addressPlaceholder: 'Escriba una dirección o lo que quiere buscar',
  go: 'Ir',
  private: 'La página está abierta solo en su pantalla. Los alumnos no la ven.',
  kept: 'La página sigue abierta, pero ahora nadie la ve.',
  hiddenNow: 'La pantalla de alumnos está oculta. La página sigue abierta y vuelve al quitar «Ocultar pantalla».',
  rehearsal: 'Sin proyector, la página se ve en una ventana aparte, en esta pantalla.',
  adhocEmpty: 'Escriba una dirección o lo que quiere buscar. La página se abre primero solo para usted.',
  noVideoControls: 'Este video se maneja en la propia página: use «Ver solo yo» o el ratón en la pantalla de alumnos.',
  videoDidNotStart: 'El video no arrancó. Puede ser privado, haber sido borrado o pedir que inicie sesión.',
  tryOtherWay: 'Probar de otra forma',
  onlyVideo: 'Solo el video',
  openAsPage: 'Abrir como página',
  mirrorHint: 'Use los botones de abajo. También puede llevar el ratón a la pantalla de alumnos y hacer clic en la página.',
  mirrorPictureHint: 'Puede hacer clic y usar la rueda del ratón sobre esta imagen.',
}

/** Sitios a un clic en la navegación libre. */
export const quickSites: { label: string; address: string }[] = [
  { label: 'Google', address: 'https://www.google.com/?hl=es' },
  { label: 'Google Maps', address: 'https://www.google.com/maps?hl=es' },
  { label: 'YouTube', address: 'https://www.youtube.com/' },
]

/** Botón para volver a intentar una página que falló (`null`: no se ofrece). */
export function retryLabel(error: BrowserFailure | null): string | null {
  if (!error) return null
  if (error === 'certificate') return null
  return error === 'crashed' ? 'Abrir de nuevo' : 'Reintentar'
}

/** Renglón del recuadro de Mi pantalla mientras la página se proyecta. */
export function mirrorCaption(b: Pick<BrowserView, 'title' | 'site'>): { lead: string; title: string; site: string } {
  const title = b.title.trim()
  return { lead: 'Los alumnos están viendo:', title: title || b.site || 'una página web', site: title ? b.site : '' }
}

/** Frase de estado del panel de controles (vacía si lo dice el recuadro de arriba). */
export function pageStatusText(input: {
  state: PageState
  browser: BrowserView | null
  /** Enlace del punto actual (`null` en la navegación libre). */
  link: Pick<LinkInfo, 'label' | 'site' | 'target'> | null
  blank: boolean
  projectorOpen: boolean
}): string {
  const { state, browser, link } = input
  switch (state) {
    case 'closed':
      if (!link) return browserTexts.adhocEmpty
      return link.target === 'browser_video' ? `${link.label}. Necesita Internet.` : `Página web: ${link.site}. Necesita Internet.`
    case 'failed':
      return browser?.message ?? 'La página no abrió. Revise la dirección o inténtelo de nuevo.'
    case 'private':
      return browserTexts.private
    case 'kept':
      return browserTexts.kept
    case 'shown':
      if (input.blank) return browserTexts.hiddenNow
      if (!input.projectorOpen) return browserTexts.rehearsal
      return ''
  }
}
