// Textos de los enlaces y del navegador de la clase, según lo que informa el núcleo.
import { describe, expect, it } from 'vitest'
import type { BrowserView, LinkInfo } from '../../shared/types'
import {
  browserTexts,
  linkBadge,
  linkHint,
  linkInApp,
  linkIntro,
  linkIsVideo,
  linkMeta,
  linkModes,
  mirrorCaption,
  pageState,
  pageStatusText,
  quickSites,
  retryLabel,
} from '../../src/lib/linkTexts'

const info = (over: Partial<LinkInfo>): LinkInfo => ({ target: 'page', label: 'Página web', site: 'www.runt.gov.co', provider: null, videoSite: null, variants: 1, ...over })
const youtube = info({ target: 'embed', label: 'Video de YouTube', site: 'www.youtube.com', provider: 'youtube', variants: 0 })
const facebook = info({ target: 'browser_video', label: 'Video de Facebook', site: 'www.facebook.com', videoSite: 'facebook', variants: 2 })
const page = info({})
const outside = info({ target: 'external', variants: 0 })

const view = (over: Partial<BrowserView> = {}): BrowserView => ({
  place: 'hidden',
  shown: false,
  adhoc: false,
  kind: 'page',
  videoSite: null,
  url: 'https://www.runt.gov.co/consulta?placa=ABC123',
  title: 'RUNT · Consulta',
  site: 'www.runt.gov.co',
  loading: false,
  canBack: false,
  canForward: false,
  editing: false,
  error: null,
  message: null,
  blocked: null,
  blockedMessage: null,
  blockedRev: 0,
  zoom: 1.25,
  cinema: false,
  video: null,
  playAsked: false,
  noVideoYet: false,
  variants: 1,
  variant: 0,
  previewRev: 0,
  ...over,
})

describe('enlaces: qué se le dice al profesor', () => {
  it('la pista del diálogo dice dónde se verá', () => {
    expect(linkHint(youtube)).toBe('Video de YouTube: se verá dentro de la aplicación.')
    expect(linkHint(facebook)).toBe('Video de Facebook: se verá en la pantalla de alumnos.')
    expect(linkHint(page)).toBe('Página web: se verá en la pantalla de alumnos.')
    expect(linkHint(outside)).toBe('Página web: se abrirá fuera de la aplicación, en otro navegador.')
  })

  it('la explicación al agregar habla del navegador de la clase solo si lo hay', () => {
    expect(linkIntro(true)).toContain('Pegue la dirección de un video o de una página web.')
    expect(linkIntro(true)).toContain('(YouTube, Vimeo, Facebook, TikTok, Instagram…)')
    expect(linkIntro(true)).toContain('Necesitan Internet durante la clase.')
    expect(linkIntro(false)).toContain('Otras páginas se abren en el navegador.')
  })

  it('«Cómo abrirlo» ofrece las cuatro formas, con «Automático» primero', () => {
    expect(linkModes.map((m) => m.value)).toEqual(['auto', 'video', 'page', 'external'])
    expect(linkModes.map((m) => m.label)).toEqual(['Automático', 'Como video (solo el video)', 'Como página web', 'Fuera de la aplicación (otro navegador)'])
  })

  it('las etiquetas dicen si se ve en la app', () => {
    expect(linkBadge(youtube, true)).toBe('Video de YouTube · se ve en la app')
    expect(linkBadge(facebook, true)).toBe('Video de Facebook · se ve en la app')
    expect(linkBadge(page, true)).toBe('Página web · se ve en la app')
    expect(linkBadge(outside, true)).toBe('Página web · se abre en otro navegador')
    expect(linkMeta(page, true)).toBe('Página web · se ve dentro de la app · necesita Internet')
    expect(linkMeta(null, true)).toBe('Enlace en línea · necesita Internet')
  })

  it('sin navegador de la clase solo los videos incrustados se ven en la app', () => {
    expect(linkInApp(youtube, false)).toBe(true)
    expect(linkInApp(facebook, false)).toBe(false)
    expect(linkInApp(page, false)).toBe(false)
    expect(linkBadge(facebook, false)).toBe('Video de Facebook · se abre en otro navegador')
    expect(linkMeta(youtube, false)).toBe('Video de YouTube · se ve dentro de la app · necesita Internet')
    expect(linkMeta(page, false)).toBe('Página web · se abre en otro navegador · necesita Internet')
  })

  it('distingue videos de páginas', () => {
    expect(linkIsVideo(youtube)).toBe(true)
    expect(linkIsVideo(facebook)).toBe(true)
    expect(linkIsVideo(page)).toBe(false)
    expect(linkIsVideo(outside)).toBe(false)
    expect(linkIsVideo(info({ target: 'external', label: 'Video de Facebook', videoSite: 'facebook' }))).toBe(true)
  })
})

describe('navegador de la clase: estado y textos', () => {
  const base = { blank: false, projectorOpen: true }

  it('estado de la página', () => {
    expect(pageState(null)).toBe('closed')
    expect(pageState(view({ place: 'private' }))).toBe('private')
    expect(pageState(view({ place: 'projected', shown: true }))).toBe('shown')
    // Con «Ocultar pantalla» la página sigue pedida para los alumnos.
    expect(pageState(view({ place: 'hidden', shown: true }))).toBe('shown')
    expect(pageState(view({ place: 'hidden' }))).toBe('kept')
    expect(pageState(view({ place: 'hidden', shown: true, error: 'offline' }))).toBe('failed')
  })

  it('sin abrir: dice qué es y que necesita Internet', () => {
    expect(pageStatusText({ ...base, state: 'closed', browser: null, link: page })).toBe('Página web: www.runt.gov.co. Necesita Internet.')
    expect(pageStatusText({ ...base, state: 'closed', browser: null, link: facebook })).toBe('Video de Facebook. Necesita Internet.')
    expect(pageStatusText({ ...base, state: 'closed', browser: null, link: null })).toBe(browserTexts.adhocEmpty)
  })

  it('solo para mí y mostrando', () => {
    const priv = view({ place: 'private' })
    expect(pageStatusText({ ...base, state: 'private', browser: priv, link: page })).toBe('La página está abierta solo en su pantalla. Los alumnos no la ven.')
    const shown = view({ place: 'projected', shown: true })
    expect(pageStatusText({ ...base, state: 'shown', browser: shown, link: page })).toBe('')
    expect(pageStatusText({ ...base, blank: true, state: 'shown', browser: shown, link: page })).toContain('La pantalla de alumnos está oculta.')
    expect(pageStatusText({ ...base, projectorOpen: false, state: 'shown', browser: shown, link: page })).toContain('Sin proyector')
    expect(pageStatusText({ ...base, state: 'kept', browser: view(), link: page })).toBe(browserTexts.kept)
  })

  it('si falla, se muestra el mensaje del núcleo y el botón que corresponde', () => {
    const offline = view({ error: 'offline', message: 'No hay Internet. Esta página no se puede mostrar ahora.' })
    expect(pageStatusText({ ...base, state: 'failed', browser: offline, link: page })).toBe('No hay Internet. Esta página no se puede mostrar ahora.')
    expect(retryLabel('offline')).toBe('Reintentar')
    expect(retryLabel('not_found')).toBe('Reintentar')
    expect(retryLabel('other')).toBe('Reintentar')
    expect(retryLabel('crashed')).toBe('Abrir de nuevo')
    // Una página que no es segura no se vuelve a intentar.
    expect(retryLabel('certificate')).toBeNull()
    expect(retryLabel(null)).toBeNull()
  })

  it('textos fijos del diseño', () => {
    expect(browserTexts.show).toBe('Mostrar a los alumnos')
    expect(browserTexts.onlyMe).toBe('Ver solo yo')
    expect(browserTexts.external).toBe('Abrir en otro navegador')
    expect(browserTexts.close).toBe('Cerrar la página')
    expect(browserTexts.bring).toBe('Traer a mi pantalla')
    expect(browserTexts.backToContent).toBe('Volver al contenido')
    expect(browserTexts.addressPlaceholder).toBe('Escriba una dirección o lo que quiere buscar')
    expect(browserTexts.videoDidNotStart).toBe('El video no arrancó. Puede ser privado, haber sido borrado o pedir que inicie sesión.')
    expect(browserTexts.noVideoControls).toBe('Este video se maneja en la propia página: use «Ver solo yo» o el ratón en la pantalla de alumnos.')
    expect(browserTexts.tryOtherWay).toBe('Probar de otra forma')
    expect(browserTexts.openAsPage).toBe('Abrir como página')
    expect(browserTexts.mirrorHint).toBe('Use los botones de abajo. También puede llevar el ratón a la pantalla de alumnos y hacer clic en la página.')
    expect(quickSites.map((q) => q.label)).toEqual(['Google', 'Google Maps', 'YouTube'])
    for (const q of quickSites) expect(q.address).toMatch(/^https:\/\/www\.(google|youtube)\.com\//)
  })

  it('el recuadro dice qué están viendo los alumnos', () => {
    expect(mirrorCaption({ title: 'RUNT · Consulta', site: 'www.runt.gov.co' })).toEqual({ lead: 'Los alumnos están viendo:', title: 'RUNT · Consulta', site: 'www.runt.gov.co' })
    // Sin título todavía (la página está cargando): el nombre del sitio, una sola vez.
    expect(mirrorCaption({ title: '  ', site: 'www.runt.gov.co' })).toEqual({ lead: 'Los alumnos están viendo:', title: 'www.runt.gov.co', site: '' })
    expect(mirrorCaption({ title: '', site: '' }).title).toBe('una página web')
  })
})
