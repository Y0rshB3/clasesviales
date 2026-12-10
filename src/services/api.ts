// Acciones del núcleo con sus tipos. Las vistas usan solo este módulo.
import { platform } from '@shared/platform'
import type * as T from '@shared/types'

const call = <R>(cmd: string, args: object = {}) => platform.invoke<R>(cmd, args)

/** Órdenes para la página abierta en el navegador de la clase. */
export type BrowserAction = 'back' | 'forward' | 'reload' | 'scroll' | 'click' | 'wheel' | 'zoom' | 'cinema' | 'variant' | 'retry'

export const api = {
  appInfo: () => call<T.AppInfo>('app.info'),
  home: () => call<T.HomeSummary>('home.summary'),
  /** Demostración: base de datos aparte que se borra al salir. */
  demo: {
    status: () => call<T.DemoStatus>('demo.status'),
    start: () => call<T.DemoStatus>('demo.start'),
    stop: () => call<T.DemoStatus>('demo.stop'),
  },

  modules: {
    list: () => call<T.Module[]>('modules.list'),
    create: (name: string, description = '') => call<T.Module>('modules.create', { name, description }),
    update: (id: string, name: string, description = '') => call<T.Module>('modules.update', { id, name, description }),
    remove: (id: string) => call<null>('modules.delete', { id }),
  },

  classes: {
    overview: () => call<T.ModuleWithClasses[]>('classes.overview'),
    list: (f: Partial<T.ClassFilter> = {}) => call<T.ClassSummary[]>('classes.list', f),
    get: (id: string) => call<T.ClassDetail>('classes.get', { id }),
    templates: () => call<T.ClassTemplate[]>('classes.templates'),
    create: (input: T.NewClass) => call<T.ClassDetail>('classes.create', input),
    update: (id: string, patch: Partial<T.ClassPatch>) => call<T.ClassDetail>('classes.update', { id, patch }),
    duplicate: (id: string, asTemplate = false, title?: string) =>
      call<T.ClassDetail>('classes.duplicate', { id, asTemplate, title }),
    remove: (id: string) => call<null>('classes.delete', { id }),
    restoreStructure: (snapshot: T.ClassDetail) => call<T.ClassDetail>('classes.restoreStructure', { snapshot }),
    addReview: (classId: string, questionIds: string[]) => call<T.ClassDetail>('classes.addReview', { classId, questionIds }),
  },

  blocks: {
    add: (b: T.NewBlock) => call<T.ClassDetail>('blocks.add', b),
    update: (id: string, patch: Partial<T.BlockPatch>) => call<T.ClassDetail>('blocks.update', { id, patch }),
    remove: (id: string) => call<T.ClassDetail>('blocks.delete', { id }),
    move: (id: string, position: number) => call<T.ClassDetail>('blocks.move', { id, position }),
  },

  items: {
    add: (i: T.NewItem) => call<T.ClassDetail>('items.add', i),
    /** Varios al final de una parte, de una vez (por ejemplo, un tema completo del manual). */
    addMany: (blockId: string, itemType: T.ItemType, refIds: string[]) => call<T.ClassDetail>('items.addMany', { blockId, itemType, refIds }),
    setPages: (id: string, pageFrom: number | null, pageTo: number | null) =>
      call<T.ClassDetail>('items.setPages', { id, pageFrom, pageTo }),
    remove: (id: string) => call<T.ClassDetail>('items.delete', { id }),
    move: (id: string, blockId: string, position: number) => call<T.ClassDetail>('items.move', { id, blockId, position }),
  },

  resources: {
    list: (f: Partial<T.ResourceFilter> = {}) => call<T.Resource[]>('resources.list', f),
    /** `forSlides`: desde el editor de diapositivas (el archivo queda dentro de la presentación). */
    import: (paths: string[], moduleId?: string | null, forSlides = false) => call<T.ImportResult[]>('resources.import', { paths, moduleId, forSlides }),
    /** `mode`: «Cómo abrirlo» (sin él, automático). */
    addLink: (title: string, url: string, mode?: T.LinkMode) =>
      call<T.Resource>('resources.addLink', { title, url, linkOpts: mode ? { mode } : undefined }),
    update: (id: string, patch: Partial<T.ResourcePatch>) => call<T.Resource>('resources.update', { id, patch }),
    setMeta: (id: string, meta: Partial<T.ResourceMeta>) => call<T.Resource>('resources.setMeta', { id, meta }),
    remove: (id: string) => call<null>('resources.delete', { id }),
    /** Temas en uso, con cuántos materiales tiene cada uno. */
    tags: () => call<T.TagCount[]>('resources.tags'),
    setTags: (id: string, tags: string[]) => call<T.Resource>('resources.setTags', { id, tags }),
  },

  links: {
    /** Qué es esa dirección y cómo se abrirá en clase (`null` si todavía no es una dirección web). */
    inspect: (url: string, mode?: T.LinkMode) => call<T.LinkInfo | null>('links.inspect', { url, mode }),
  },

  converters: {
    status: (refresh = false) => call<T.ConverterStatus>('converters.status', { refresh }),
  },

  slides: {
    create: (title: string, moduleId?: string | null) => call<T.Resource>('slides.create', { title, moduleId: moduleId ?? null }),
    get: (id: string) => call<T.SlidesDoc>('slides.get', { id }),
    save: (id: string, title: string | null, deck: T.SlideDeck) => call<T.Resource>('slides.save', { id, title, deck }),
    duplicate: (id: string) => call<T.Resource>('slides.duplicate', { id }),
    createFromDraft: (title: string, deck: T.SlideDeck) => call<T.Resource>('slides.createFromDraft', { title, deck }),
    /** Cuadros de texto de un PowerPoint y su fondo sin textos (la primera vez convierte una copia). */
    pptxLayout: (resourceId: string) => call<T.PptxEditable>('slides.pptxLayout', { resourceId }),
    /** Guarda una copia del PowerPoint original con los textos cambiados. */
    exportPptx: (id: string, path: string) => call<{ path: string; edited: number; others: number }>('slides.exportPptx', { id, path }),
  },

  questions: {
    list: (f: Partial<T.QuestionFilter> = {}) => call<T.Question[]>('questions.list', f),
    categories: () => call<string[]>('questions.categories'),
    create: (input: T.QuestionInput) => call<T.Question>('questions.create', { input }),
    createMany: (inputs: T.QuestionInput[]) => call<T.Question[]>('questions.createMany', { inputs }),
    update: (id: string, input: T.QuestionInput) => call<T.Question>('questions.update', { id, input }),
    setStatus: (ids: string[], status: T.QuestionStatus) => call<number>('questions.setStatus', { ids, status }),
    remove: (id: string) => call<null>('questions.delete', { id }),
  },

  legal: {
    sources: () => call<T.LegalSource[]>('legal.sources'),
    createSource: (input: T.SourceInput) => call<T.LegalSource>('legal.createSource', { input }),
    updateSource: (id: string, input: T.SourceInput) => call<T.LegalSource>('legal.updateSource', { id, input }),
    removeSource: (id: string) => call<null>('legal.deleteSource', { id }),
    articles: (f: Partial<T.ArticleFilter> = {}) => call<T.LegalArticle[]>('legal.articles', f),
    createArticle: (input: T.ArticleInput) => call<T.LegalArticle>('legal.createArticle', { input }),
    updateArticle: (id: string, input: T.ArticleInput) => call<T.LegalArticle>('legal.updateArticle', { id, input }),
    removeArticle: (id: string) => call<null>('legal.deleteArticle', { id }),
    /** Separa el texto de una norma en artículos (no guarda nada). */
    parse: (text: string) => call<T.ArticleDraft[]>('legal.parse', { text }),
    parseSections: (text: string) => call<T.ArticleDraft[]>('legal.parseSections', { text }),
    /** Trae la página o el PDF oficial que indicó el profesor. */
    fetchUrl: (url: string) => call<T.FetchedLaw>('legal.fetchUrl', { url }),
    /** Guarda lo traído. Lo que ya estaba en la fuente (mismo número o título) se actualiza en su sitio. */
    importArticles: (target: T.ImportTarget, articles: T.ArticleDraft[]) => call<T.ImportReport>('legal.importArticles', { target, articles }),
    /** «Revisé todo»: marca como validados la fuente y todo lo que tiene. */
    validateAll: (sourceId: string) => call<{ count: number }>('legal.validateAll', { sourceId }),
    setSummary: (id: string, summary: string, status: T.SummaryStatus) => call<T.LegalArticle>('legal.setSummary', { id, summary, status }),
    setFavorite: (entity: 'article' | 'infraction', id: string, favorite: boolean) => call<null>('legal.setFavorite', { entity, id, favorite }),
    /** Separa las infracciones del texto oficial (no guarda nada). */
    parseInfractions: (text: string) => call<T.InfractionDraft[]>('legal.parseInfractions', { text }),
    importInfractions: (target: T.ImportTarget, infractions: T.InfractionDraft[]) =>
      call<{ sourceId: string; count: number }>('legal.importInfractions', { target, infractions }),
    infractions: (f: Partial<T.InfractionFilter> = {}) => call<T.Infraction[]>('legal.infractions', f),
    createInfraction: (input: T.InfractionInput) => call<T.Infraction>('legal.createInfraction', { input }),
    updateInfraction: (id: string, input: T.InfractionInput) => call<T.Infraction>('legal.updateInfraction', { id, input }),
    removeInfraction: (id: string) => call<null>('legal.deleteInfraction', { id }),
  },

  sessions: {
    list: (classId?: string) => call<T.SessionSummary[]>('sessions.list', { classId }),
    get: (id: string) => call<T.SessionDetail>('sessions.get', { id }),
    remove: (id: string) => call<null>('sessions.delete', { id }),
    exportCsv: (id: string, path: string) => call<string>('sessions.exportCsv', { id, path }),
    deleteStudentAnswers: () => call<number>('sessions.deleteStudentAnswers'),
  },

  files: {
    readText: (path: string) => call<string>('files.readText', { path }),
    writeText: (path: string, text: string) => call<string>('files.writeText', { path, text }),
  },

  /** Carga inicial: el manual oficial que viene con la aplicación. */
  starter: {
    /** Nombre del manual que trae la aplicación, si trae alguno. */
    available: () => call<string | null>('starter.available'),
    /** Lo deja en Materiales. Sin `force`, solo la primera vez y si el profesor aún no lo tiene. */
    manual: (force = false) => call<T.StarterManual | null>('starter.manual', { force }),
  },
  settings: {
    get: () => call<T.Settings>('settings.get'),
    update: (patch: Partial<T.Settings>) => call<T.Settings>('settings.update', { patch }),
    setGeminiKey: (key: string) => call<T.Settings>('settings.setGeminiKey', { key }),
    clearGeminiKey: () => call<T.Settings>('settings.clearGeminiKey'),
  },

  trash: {
    list: () => call<T.TrashItem[]>('trash.list'),
    restore: (entity: string, id: string) => call<null>('trash.restore', { entity, id }),
    empty: () => call<number>('trash.empty'),
  },

  backup: {
    create: (path: string) => call<T.BackupManifest>('backup.create', { path }),
    inspect: (path: string) => call<T.BackupManifest>('backup.inspect', { path }),
    restore: (path: string) => call<T.BackupManifest>('backup.restore', { path }),
  },

  classroom: {
    state: () => call<T.PrivateView>('classroom.state'),
    start: (classId: string, groupLabel = '', rehearsal = false) =>
      call<T.PrivateView>('classroom.start', { classId, groupLabel, rehearsal }),
    show: () => call<null>('classroom.show'),
    next: () => call<boolean>('classroom.next'),
    prev: () => call<boolean>('classroom.prev'),
    goto: (index: number) => call<null>('classroom.goto', { index }),
    setPage: (page: number) => call<null>('classroom.setPage', { page }),
    blank: (blank?: boolean) => call<boolean>('classroom.blank', { blank: blank ?? null }),
    video: (action: string, value?: number) => call<null>('classroom.video', { action, value: value ?? null }),
    /**
     * «Cómo abrirlo» para el enlace del punto actual, sin salir de la clase.
     * `remember`: también queda guardado en el enlace. `play`: se reproduce enseguida de la forma nueva.
     */
    linkMode: (mode: T.LinkMode, remember = true, play = false) => call<null>('classroom.linkMode', { mode, remember, play }),
    question: (action: 'show' | 'close' | 'results' | 'reveal') => call<null>('classroom.question', { action }),
    countdown: (minutes: number, message = '') => call<null>('classroom.countdown', { minutes, message }),
    countdownStop: () => call<null>('classroom.countdownStop'),
    videoStatus: (st: T.VideoStatus) => call<null>('classroom.videoStatus', st),
    showJoin: () => call<null>('classroom.showJoin'),
    setMinutes: (block: number, minutes: number) => call<null>('classroom.setMinutes', { block, minutes }),
    end: () => call<null>('classroom.end'),
  },

  /** Navegador de la clase: páginas web y videos de otras plataformas (solo Mi pantalla). */
  browser: {
    /** «Ver solo yo» o «Mostrar a los alumnos» para el enlace del punto actual. */
    open: (place: T.BrowserShow) => call<T.PrivateView>('browser.open', { place }),
    /** «Ir»: una dirección o lo que se quiere buscar. */
    go: (text: string) => call<T.PrivateView>('browser.go', { text }),
    /** Cambia a quién se le muestra la página abierta. */
    place: (place: T.BrowserShow) => call<null>('browser.place', { place }),
    command: <R = null>(action: BrowserAction, extra: { value?: number; x?: number; y?: number; on?: boolean } = {}) =>
      call<R>('browser.command', { action, ...extra }),
    /** «Cerrar la página» / «Volver al contenido». */
    close: () => call<null>('browser.close'),
    /** «Navegador»: navegación libre (no abre nada ni cambia lo que ven los alumnos). */
    adhoc: () => call<null>('browser.adhoc'),
    clearData: () => call<null>('browser.clearData'),
  },

  projection: {
    monitors: () => call<T.MonitorInfo[]>('projection.monitors'),
    rename: (monitorId: string, name: string) => call<T.MonitorInfo[]>('projection.rename', { monitorId, name }),
    open: (monitorId?: string) => call<null>('projection.open', { monitorId: monitorId ?? null }),
    close: () => call<null>('projection.close'),
  },

  live: {
    start: (test = false) => call<T.PrivateView>('live.start', { test }),
    stop: () => call<null>('live.stop'),
    launch: (seconds?: number) => call<null>('live.launch', { seconds: seconds ?? null }),
    phase: (phase: T.AudiencePhase) => call<null>('live.phase', { phase }),
    setIp: (ip: string) => call<null>('live.setIp', { ip }),
    remove: (participantId: string) => call<null>('live.remove', { participantId }),
  },

  /** Sugerencias del profesor (se guardan aquí; él decide cuándo enviarlas). */
  suggestions: {
    list: () => call<T.Suggestion[]>('suggestions.list'),
    create: (kind: T.SuggestionKind, text: string) => call<T.Suggestion>('suggestions.create', { kind, text }),
    markSent: (ids: string[]) => call<number>('suggestions.markSent', { ids }),
    remove: (id: string) => call<null>('suggestions.delete', { id }),
  },

  /** Versiones nuevas de Aula Digital. */
  update: {
    version: () => call<T.UpdateStatus>('update.version'),
    check: () => call<T.UpdateStatus>('update.check'),
    install: () => call<null>('update.install'),
    progress: () => call<T.UpdateProgress | null>('update.progress'),
  },

  ai: {
    status: () => call<T.AiStatus>('ai.status'),
    run: (request: T.AiRequest) => call<T.AiResult>('ai.run', { request }),
    cancel: (jobId: string) => call<null>('ai.cancel', { jobId }),
    saveDrafts: (drafts: T.DraftQuestion[], category = '') => call<T.Question[]>('ai.saveDrafts', { drafts, category }),
    clearHistory: () => call<number>('ai.clearHistory'),
  },
}
