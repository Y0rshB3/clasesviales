<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { ArrowUp, BookOpen, BookText, CheckCheck, ChevronDown, ChevronRight, ChevronsUpDown, Download, FileText, Heart, Info, ListPlus, MessageSquareText, Pencil, Plus, Scale, Sparkles, Trash2, Truck } from 'lucide-vue-next'
import type { ArticleInput, Infraction, InfractionInput, LegalArticle, LegalSource, SourceInput, ValidationStatus } from '@shared/types'
import { articleLabel, articleName, lawParts } from '@shared/lawFormat'
import ArticleBody from '@shared/components/ArticleBody.vue'
import AudienceStage from '@shared/components/AudienceStage.vue'
import { pageCount } from '@shared/pdf'
import { finePesos, fineUnits, formatPesos, parseAmount } from '@/lib/fines'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { validationStatuses } from '@/texts/es'
import Modal from '@/components/Modal.vue'
import ImportLawDialog from '@/components/ImportLawDialog.vue'
import UseInClassDialog from '@/components/UseInClassDialog.vue'
import { byTopic, pagesLabel } from '@/lib/dictionary'
import { starter, starterProgress } from '@/lib/starter'

const ui = useUi()
const sources = ref<LegalSource[]>([])
const sourceId = ref<string | null>(null)
const articles = ref<LegalArticle[]>([])
const search = ref('')
const sourceForm = ref<(SourceInput & { id: string | null }) | null>(null)
const articleForm = ref<(ArticleInput & { id: string | null; kind: LegalArticle['sourceKind'] }) | null>(null)

async function loadSources() {
  sources.value = (await ui.attempt(() => api.legal.sources())) ?? []
  if (!sourceId.value && sources.value.length) sourceId.value = sources.value[0].id
}
const tab = ref<'articles' | 'infractions'>('articles')
const favorites = ref(false)
const infractions = ref<Infraction[]>([])
async function loadArticles() {
  const f = { sourceId: search.value ? null : sourceId.value, search: search.value || null, favorites: favorites.value }
  articles.value = (await ui.attempt(() => api.legal.articles(f))) ?? []
  infractions.value = (await ui.attempt(() => api.legal.infractions(f))) ?? []
}
const route = useRoute()
onMounted(async () => {
  await loadSources()
  // «Ver» en el aviso de la carga inicial: abre directamente esa fuente.
  const wanted = route.query.fuente
  if (typeof wanted === 'string' && sources.value.some((s) => s.id === wanted)) sourceId.value = wanted
  await loadArticles()
  // Desde el asistente: «Buscar y guardar artículos» abre «Traer artículos» con lo que escribió.
  const q = route.query.traer
  if (typeof q === 'string' && q) {
    // «manual»: desde «Para empezar», directo a elegir el PDF del manual.
    importOrigin.value = q === 'manual' ? 'pdf' : 'web'
    importQuery.value = q === '1' || q === 'manual' ? '' : q
    importing.value = true
  }
})
watch([sourceId, favorites], loadArticles)
// La carga inicial (el manual que viene con la aplicación) puede terminar con esta pantalla abierta.
const loadingManual = computed(() => starterProgress(starter))
/** Nombre del manual que viene con la aplicación, si trae alguno. */
const starterName = ref<string | null>(null)
onMounted(async () => {
  starterName.value = await api.starter.available().catch(() => null)
})
watch(
  () => starter.phase,
  async (phase) => {
    if (phase !== 'done') return
    await loadSources()
    if (starter.sourceId && sources.value.some((s) => s.id === starter.sourceId)) sourceId.value = starter.sourceId
    await loadArticles()
  },
)
let t: number | undefined
watch(search, () => {
  window.clearTimeout(t)
  t = window.setTimeout(loadArticles, 200)
})

const current = computed(() => sources.value.find((s) => s.id === sourceId.value) ?? null)
/** La fuente elegida es una guía de estudio (manual): se habla de «secciones». */
const isGuide = computed(() => !search.value && current.value?.kind === 'guide')
const countLabel = (s: LegalSource) =>
  s.kind === 'guide' ? `${s.articleCount} ${s.articleCount === 1 ? 'sección' : 'secciones'}` : `${s.articleCount} artículo${s.articleCount === 1 ? '' : 's'}`
/** Sangría de una sección según su nivel (1.2.1 más adentro que 1.2). */
const depth = (a: LegalArticle) => (a.sourceKind === 'guide' && a.number ? Math.min(3, a.number.split('.').length - 1) : 0)

// ---------- Ver la página del PDF ----------
const pdfView = ref<{ resourceId: string; page: number; count: number; title: string } | null>(null)
async function openPdf(a: LegalArticle) {
  if (!a.pdfId) return
  pdfView.value = { resourceId: a.pdfId, page: a.page ?? 1, count: 0, title: [articleName(a), a.sourceName].join(' · ') }
  const n = await ui.attempt(() => pageCount(a.pdfId!))
  if (n && pdfView.value) pdfView.value.count = n
}
const pdfStage = computed(() =>
  pdfView.value ? { revision: 1, stage: { type: 'pdf' as const, resourceId: pdfView.value.resourceId, page: pdfView.value.page } } : null,
)

function newSource() {
  sourceForm.value = { id: null, name: '', issuer: '', url: '', consultedAt: new Date().toISOString().slice(0, 10), notes: '', validationStatus: 'pending' }
}
function editSource(s: LegalSource) {
  sourceForm.value = { id: s.id, name: s.name, issuer: s.issuer, url: s.url, consultedAt: s.consultedAt, notes: s.notes, validationStatus: s.validationStatus }
}
async function saveSource() {
  const f = sourceForm.value
  if (!f) return
  const { id, ...input } = f
  const r = await ui.attempt(() => (id ? api.legal.updateSource(id, input) : api.legal.createSource(input)))
  if (r) {
    sourceForm.value = null
    sourceId.value = r.id
    await loadSources()
    await loadArticles()
  }
}
async function removeSource(s: LegalSource) {
  if ((await ui.attempt(() => api.legal.removeSource(s.id))) === undefined) return
  sourceId.value = null
  await loadSources()
  await loadArticles()
  ui.toast(`«${s.name}» enviada a la papelera.`, 'info', { label: 'Deshacer', run: async () => { await api.trash.restore('legal_sources', s.id); await loadSources(); await loadArticles() } })
}

function newArticle() {
  if (!sourceId.value) return
  articleForm.value = { id: null, sourceId: sourceId.value, number: '', title: '', text: '', category: '', modifications: '', validationStatus: 'pending', kind: current.value?.kind ?? 'law' }
}
function editArticle(a: LegalArticle) {
  articleForm.value = {
    id: a.id,
    sourceId: a.sourceId,
    number: a.number,
    title: a.title,
    text: a.text,
    category: a.category,
    modifications: a.modifications,
    validationStatus: a.validationStatus,
    kind: a.sourceKind,
  }
}
async function saveArticle() {
  const f = articleForm.value
  if (!f) return
  const { id, kind: _kind, ...input } = f
  if (await ui.attempt(() => (id ? api.legal.updateArticle(id, input) : api.legal.createArticle(input)))) {
    articleForm.value = null
    await loadSources()
    await loadArticles()
  }
}
async function removeArticle(a: LegalArticle) {
  if ((await ui.attempt(() => api.legal.removeArticle(a.id))) === undefined) return
  await loadArticles()
  ui.toast(a.sourceKind === 'guide' ? 'Sección enviada a la papelera.' : 'Artículo enviado a la papelera.', 'info', { label: 'Deshacer', run: async () => { await api.trash.restore('legal_articles', a.id); await loadArticles() } })
}

const badge = (v: ValidationStatus) => (v === 'validated' ? 'badge-ok' : 'badge-warn')

// ---------- Como en un código de consulta ----------
/** Artículos agrupados por capítulo, en el orden de la norma. */
const groups = computed(() => byTopic(articles.value))

// ---------- Como un diccionario: «Usar en una clase» un tema completo o una sola entrada ----------
const useIn = ref<{ title: string; articles: LegalArticle[] } | null>(null)
function useTopic(g: { category: string; items: LegalArticle[] }) {
  useIn.value = { title: g.category || current.value?.name || 'Sin tema', articles: g.items }
}
function useArticle(a: LegalArticle) {
  useIn.value = { title: articleName(a) || a.sourceName, articles: [a] }
}
// Un manual tiene cientos de secciones: sus grupos (los títulos del índice) se pliegan.
// Empiezan plegados si es largo; al buscar o al ver solo favoritos se muestra todo.
const FOLD_FROM = 16
const foldable = computed(() => isGuide.value && !favorites.value && groups.value.length > 1 && articles.value.length >= FOLD_FROM)
/** Grupos que el profesor abrió, por fuente (al cambiar de fuente vuelven a plegarse). */
const openGroups = ref(new Set<string>())
watch(sourceId, () => (openGroups.value = new Set()))
const groupKey = (g: { category: string; items: LegalArticle[] }) => `${g.category}\u0000${g.items[0]?.id ?? ''}`
const groupOpen = (g: { category: string; items: LegalArticle[] }) => !foldable.value || openGroups.value.has(groupKey(g))
function toggleGroup(g: { category: string; items: LegalArticle[] }) {
  const next = new Set(openGroups.value)
  const k = groupKey(g)
  if (next.has(k)) next.delete(k)
  else next.add(k)
  openGroups.value = next
}
const allGroupsOpen = computed(() => groups.value.every((g) => openGroups.value.has(groupKey(g))))
function toggleGroups() {
  openGroups.value = allGroupsOpen.value ? new Set() : new Set(groups.value.map(groupKey))
}
const groupCount = (g: { items: LegalArticle[] }) => {
  const n = g.items.length
  const pending = g.items.filter((a) => a.validationStatus === 'pending').length
  // Al final, de qué páginas del PDF sale el tema.
  const pages = pagesLabel(g.items)
  return `${n} ${n === 1 ? 'entrada' : 'entradas'}${pending ? ` · ${pending} por revisar` : ''}${pages ? ` · ${pages}` : ''}`
}

// ---------- «Revisé todo» ----------
/** Queda algo «Pendiente de validación» en la fuente elegida. */
const hasPending = computed(
  () =>
    !!current.value &&
    !search.value &&
    !favorites.value &&
    (current.value.validationStatus !== 'validated' ||
      articles.value.some((a) => a.validationStatus === 'pending') ||
      infractions.value.some((i) => i.validationStatus === 'pending')),
)
const confirmValidate = ref(false)
async function validateAll() {
  const s = current.value
  if (!s) return
  const r = await ui.attempt(() => api.legal.validateAll(s.id))
  confirmValidate.value = false
  if (!r) return
  await loadSources()
  await loadArticles()
  ui.toast(`Listo: «${s.name}» y todo lo que tiene quedaron como validados.`, 'ok')
}

const allOpen = ref(false)
const toggled = ref(new Set<string>())
const isOpen = (id: string) => allOpen.value !== toggled.value.has(id)
function toggleOpen(id: string) {
  const t = new Set(toggled.value)
  if (t.has(id)) t.delete(id)
  else t.add(id)
  toggled.value = t
}
function toggleAll() {
  allOpen.value = !allOpen.value
  toggled.value = new Set()
}
const isLong = (text: string) => lawParts(text).blocks.length > 2

async function toggleFavorite(entity: 'article' | 'infraction', item: { id: string; favorite: boolean }) {
  const next = !item.favorite
  if ((await ui.attempt(() => api.legal.setFavorite(entity, item.id, next))) === undefined) return
  item.favorite = next
  if (favorites.value && !next) await loadArticles()
}

// «Ir arriba»: aparece al bajar.
const scrolled = ref(false)
let scroller: HTMLElement | null = null
const onScroll = () => (scrolled.value = (scroller?.scrollTop ?? 0) > 500)
onMounted(() => {
  scroller = document.querySelector('main')
  scroller?.addEventListener('scroll', onScroll)
})
onBeforeUnmount(() => scroller?.removeEventListener('scroll', onScroll))
function toTop() {
  scroller?.scrollTo({ top: 0, behavior: 'smooth' })
}

// ---------- Infracciones ----------
const fineValues = computed(() => ({ uvb: ui.settings?.fineUvbValue ?? 0, smldv: ui.settings?.fineSmldvValue ?? 0 }))
const valuesForm = ref({ year: '', uvb: '', smldv: '' })
watch(
  () => ui.settings,
  (st) => {
    valuesForm.value = {
      year: st?.fineValuesYear ?? '',
      uvb: st?.fineUvbValue ? String(st.fineUvbValue).replace('.', ',') : '',
      smldv: st?.fineSmldvValue ? String(st.fineSmldvValue).replace('.', ',') : '',
    }
  },
  { immediate: true },
)
async function saveValues() {
  const f = valuesForm.value
  const uvb = f.uvb.trim() ? parseAmount(f.uvb) : 0
  const smldv = f.smldv.trim() ? parseAmount(f.smldv) : 0
  if (uvb == null || smldv == null) return ui.toast('Escriba los valores en pesos, solo con números (por ejemplo, 12.110).', 'error')
  const r = await ui.attempt(() => ui.updateSettings({ fineUvbValue: uvb, fineSmldvValue: smldv, fineValuesYear: f.year.trim() }))
  if (r !== undefined) ui.toast('Valores guardados: las multas se calculan en pesos.', 'ok')
}
const infPesos = (i: Infraction) => finePesos(i, fineValues.value)
/** Lo que sigue después de la descripción. */
const infRest = (i: Infraction) => (i.text.startsWith(i.title) ? i.text.slice(i.title.length).trim() : i.text)

const infForm = ref<(Omit<InfractionInput, 'smldv' | 'uvb'> & { id: string | null; smldv: string; uvb: string }) | null>(null)
function newInfraction() {
  if (!sourceId.value) return
  infForm.value = { id: null, sourceId: sourceId.value, code: '', title: '', text: '', smldv: '', uvb: '', immobilization: false, legalRefs: '', explanation: '', modifications: '', validationStatus: 'pending' }
}
function editInfraction(i: Infraction) {
  infForm.value = {
    id: i.id,
    sourceId: i.sourceId,
    code: i.code,
    title: i.title,
    text: i.text,
    smldv: i.smldv != null ? String(i.smldv).replace('.', ',') : '',
    uvb: i.uvb != null ? String(i.uvb).replace('.', ',') : '',
    immobilization: i.immobilization,
    legalRefs: i.legalRefs,
    explanation: i.explanation,
    modifications: i.modifications,
    validationStatus: i.validationStatus,
  }
}
async function saveInfraction() {
  const f = infForm.value
  if (!f) return
  const smldv = f.smldv.trim() ? parseAmount(f.smldv) : null
  const uvb = f.uvb.trim() ? parseAmount(f.uvb) : null
  if ((f.smldv.trim() && smldv == null) || (f.uvb.trim() && uvb == null)) return ui.toast('La multa debe ser un número (por ejemplo, 15 o 52,28).', 'error')
  const { id, ...rest } = f
  const input: InfractionInput = { ...rest, smldv, uvb }
  if (await ui.attempt(() => (id ? api.legal.updateInfraction(id, input) : api.legal.createInfraction(input)))) {
    infForm.value = null
    await loadSources()
    await loadArticles()
  }
}
async function removeInfraction(i: Infraction) {
  if ((await ui.attempt(() => api.legal.removeInfraction(i.id))) === undefined) return
  await loadArticles()
  ui.toast(`Infracción ${i.code} enviada a la papelera.`, 'info', { label: 'Deshacer', run: async () => { await api.trash.restore('infractions', i.id); await loadArticles() } })
}

// ---------- Traer artículos ----------
const importing = ref(false)
const importQuery = ref('')
const importOrigin = ref<'web' | 'pdf'>('web')
async function afterImport(id: string) {
  search.value = ''
  sourceId.value = id
  await loadSources()
  await loadArticles()
}

// ---------- Resumen en palabras simples ----------
const aiEnabled = computed(() => (ui.settings?.aiProvider ?? 'none') !== 'none')
const summaryFor = ref<LegalArticle | null>(null)
const summaryText = ref('')
const summaryReviewed = ref(false)
const summaryFromAi = ref(false)
const summaryBusy = ref(false)
let summaryJob = ''

function openSummary(a: LegalArticle) {
  summaryFor.value = a
  summaryText.value = a.summary
  summaryReviewed.value = a.summaryStatus === 'approved'
  summaryFromAi.value = false
}
async function askAi() {
  const a = summaryFor.value
  if (!a) return
  summaryBusy.value = true
  summaryJob = `resumen-${Date.now()}`
  const r = await ui.attempt(() => api.ai.run({ action: 'summarize_article', articleIds: [a.id], jobId: summaryJob, topic: '', difficulty: '', text: '', count: null, optionCount: null, minutes: null }))
  summaryBusy.value = false
  if (!r) return
  summaryText.value = r.text
  summaryFromAi.value = true
  summaryReviewed.value = false
}
function closeSummary() {
  if (summaryBusy.value) api.ai.cancel(summaryJob).catch(() => {})
  summaryBusy.value = false
  summaryFor.value = null
}
async function saveSummary() {
  const a = summaryFor.value
  if (!a) return
  const r = await ui.attempt(() => api.legal.setSummary(a.id, summaryText.value, summaryReviewed.value ? 'approved' : 'draft'))
  if (!r) return
  summaryFor.value = null
  await loadArticles()
  ui.toast(r.summaryStatus === 'approved' ? 'Resumen guardado. Se mostrará en el proyector.' : r.summaryStatus === 'draft' ? 'Resumen guardado como borrador: no se proyecta hasta que lo revise.' : 'Resumen quitado.', 'ok')
}
</script>

<template>
  <div class="page" data-testid="legislation">
    <div class="page-head">
      <div>
        <h1>Normativa</h1>
        <p class="page-sub">Normas y artículos que respaldan sus preguntas. Usted los carga desde las fuentes oficiales.</p>
      </div>
      <span class="spacer" />
      <input v-model="search" class="input" style="max-width: 300px" placeholder="Buscar en todos los artículos…" aria-label="Buscar artículos" />
      <button class="btn btn-lg" data-testid="new-source" @click="newSource"><Plus :size="20" /> Nueva fuente</button>
      <button class="btn btn-primary btn-lg" data-testid="import-law" @click="importing = true"><Download :size="20" /> Traer artículos</button>
    </div>

    <div class="notice">
      <Info :size="20" class="icon" />
      <span>
        Aula Digital no trae legislación incluida. Con <strong>«Traer artículos»</strong> la busca en Internet, la toma de la página o del PDF oficial (o del
        texto que pegue) y usted elige qué artículos e infracciones guardar. Use el texto <strong>vigente</strong>: así se ve cómo se actualizó cada
        artículo («modificado por…»). Todo queda como <strong>«Pendiente de validación»</strong> hasta que lo compare con el texto oficial.
        <template v-if="starterName">
          El <strong>manual oficial de conducción</strong> del Ministerio de Transporte y la ANSV sí viene incluido, como <strong>guía de estudio</strong>,
          separado por los temas de su índice.
        </template>
        <template v-else>
          También puede traer una <strong>guía de estudio</strong> en PDF, como el manual oficial de conducción del Ministerio de Transporte y la ANSV: se
          separa por las secciones de su índice.
        </template>
      </span>
    </div>

    <div class="grid" style="grid-template-columns: 300px minmax(0, 1fr); align-items: start">
      <div class="card col" style="gap: 4px">
        <h3 style="margin-bottom: 6px">Fuentes</h3>
        <button
          v-for="s in sources"
          :key="s.id"
          class="list-item clickable"
          style="border: 0; background: none; text-align: left; font: inherit; color: inherit; width: 100%"
          :style="s.id === sourceId && !search ? 'background: var(--blue-50)' : ''"
          @click="search = ''; sourceId = s.id"
        >
          <BookOpen v-if="s.kind === 'guide'" :size="18" />
          <Scale v-else :size="18" />
          <span class="spacer">
            <strong>{{ s.name }}</strong><br />
            <span class="subtle"
              >{{ countLabel(s) }}<template v-if="s.kind === 'guide'"> · guía de estudio</template
              ><template v-if="s.infractionCount"> · {{ s.infractionCount }} infracci{{ s.infractionCount === 1 ? 'ón' : 'ones' }}</template></span
            >
          </span>
          <span class="badge" :class="badge(s.validationStatus)">{{ s.validationStatus === 'validated' ? '✓' : '!' }}</span>
        </button>
        <p v-if="loadingManual" class="subtle" data-testid="starter-loading">Aula Digital ya trae el manual oficial de conducción. {{ loadingManual }}</p>
        <p v-else-if="!sources.length" class="subtle">Agregue la primera fuente, por ejemplo el código o la ley de tránsito vigente.</p>
      </div>

      <div class="col">
        <div v-if="current && !search" class="card">
          <div class="row source-head">
            <div class="spacer source-title">
              <h2>{{ current.name }}</h2>
              <p class="subtle">
                {{ current.issuer || 'Emisor sin indicar' }}<span v-if="current.consultedAt"> · consultada el {{ current.consultedAt }}</span>
              </p>
              <a v-if="current.url" :href="current.url" class="small" target="_blank" rel="noreferrer">{{ current.url }}</a>
            </div>
            <div class="row source-actions">
            <span v-if="current.kind === 'guide'" class="badge badge-blue" data-testid="source-guide"><BookOpen :size="14" /> Guía de estudio</span>
            <span class="badge" :class="badge(current.validationStatus)">{{ validationStatuses[current.validationStatus] }}</span>
            <button v-if="hasPending" class="btn btn-sm" data-testid="validate-all" @click="confirmValidate = true">
              <CheckCheck :size="16" /> Ya revisé todo
            </button>
            <button class="btn btn-sm" @click="editSource(current)"><Pencil :size="16" /> Editar</button>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar fuente" @click="removeSource(current)"><Trash2 :size="16" /></button>
            <button class="btn btn-primary" data-testid="new-article" @click="newArticle"><Plus :size="18" /> {{ current.kind === 'guide' ? 'Sección' : 'Artículo' }}</button>
            </div>
          </div>
          <p v-if="current.kind === 'guide'" class="small subtle" style="margin: 8px 0 0" data-testid="source-guide-note">
            Material oficial para aprender y sacar preguntas. No reemplaza la norma: para lo que dice la ley y las multas, use la norma vigente.
          </p>
        </div>
        <div class="row law-tabs">
          <div class="chips" role="tablist">
            <button class="chip" role="tab" :aria-pressed="tab === 'articles'" data-testid="tab-articles" @click="tab = 'articles'">
              {{ isGuide ? 'Secciones' : 'Artículos' }} ({{ articles.length }})
            </button>
            <button class="chip" role="tab" :aria-pressed="tab === 'infractions'" data-testid="tab-infractions" @click="tab = 'infractions'">
              Infracciones ({{ infractions.length }})
            </button>
          </div>
          <span class="spacer" />
          <button v-if="foldable && tab === 'articles'" class="chip" data-testid="toggle-groups" @click="toggleGroups">
            <ChevronsUpDown :size="16" /> {{ allGroupsOpen ? 'Cerrar los temas' : 'Abrir todos los temas' }}
          </button>
          <button class="chip" :aria-pressed="favorites" data-testid="only-favorites" @click="favorites = !favorites">
            <Heart :size="16" :fill="favorites ? 'currentColor' : 'none'" /> Solo favoritos
          </button>
        </div>

        <!-- Artículos, por capítulo -->
        <template v-if="tab === 'articles'">
          <section v-for="(g, gi) in groups" :key="gi" class="col" style="gap: 12px">
            <div v-if="foldable || g.category" class="law-group-row">
              <button
                v-if="foldable"
                class="law-group law-group--fold"
                :aria-expanded="groupOpen(g)"
                data-testid="law-group"
                @click="toggleGroup(g)"
              >
                <component :is="groupOpen(g) ? ChevronDown : ChevronRight" :size="20" />
                <span class="spacer">{{ g.category || 'Sin tema' }}</span>
                <span class="law-group-count">{{ groupCount(g) }}</span>
              </button>
              <h3 v-else class="law-group" data-testid="law-group">{{ g.category }}</h3>
              <button class="btn btn-sm law-group-use" data-testid="group-use" :title="`Agregar todo «${g.category || 'Sin tema'}» a una clase`" @click="useTopic(g)">
                <ListPlus :size="16" /> Usar este tema en una clase
              </button>
            </div>
            <article
              v-for="a in groupOpen(g) ? g.items : []"
              :key="a.id"
              class="card law-card"
              :style="{ marginLeft: `${depth(a) * 20}px` }"
              data-testid="article-card"
            >
              <div class="row law-card-head">
                <span v-if="articleLabel(a) || a.sourceKind !== 'guide'" class="law-chip">{{ articleLabel(a) || 'Artículo' }}</span>
                <span v-if="search" class="badge">{{ a.sourceName }}</span>
                <span class="spacer" />
                <button
                  class="law-heart"
                  :class="{ on: a.favorite }"
                  :aria-pressed="a.favorite"
                  :aria-label="a.favorite ? 'Quitar de favoritos' : 'Agregar a favoritos'"
                  data-testid="article-favorite"
                  @click="toggleFavorite('article', a)"
                >
                  <Heart :size="22" :fill="a.favorite ? 'currentColor' : 'none'" />
                </button>
                <button v-if="a.pdfId && a.page" class="btn btn-sm" data-testid="article-pdf" @click="openPdf(a)">
                  <FileText :size="16" /> Ver en el PDF · pág. {{ a.page }}
                </button>
                <button class="btn btn-sm" data-testid="article-summary" @click="openSummary(a)">
                  <MessageSquareText :size="16" /> {{ a.summary ? 'Resumen' : 'Resumir' }}
                </button>
                <button class="btn btn-sm" data-testid="article-use" @click="useArticle(a)"><ListPlus :size="16" /> Usar en una clase</button>
                <button class="btn btn-ghost btn-icon btn-sm" aria-label="Editar" @click="editArticle(a)"><Pencil :size="16" /></button>
                <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar" @click="removeArticle(a)"><Trash2 :size="16" /></button>
              </div>
              <h3 v-if="a.title" class="law-title">{{ a.title }}</h3>
              <ArticleBody :text="a.text" :modifications="a.modifications" :collapsed="!isOpen(a.id)" />
              <button v-if="isLong(a.text)" class="btn btn-ghost btn-sm law-toggle" data-testid="article-toggle" @click="toggleOpen(a.id)">
                {{ isOpen(a.id) ? 'Ver menos' : 'Ver todo' }}
              </button>
              <div v-if="a.summary" class="article-summary" data-testid="article-summary-text">
                <strong class="small">En palabras simples:</strong> <span class="small">{{ a.summary }}</span>
              </div>
              <div class="row" style="gap: 6px">
                <span v-if="a.summaryStatus === 'draft'" class="badge badge-warn">Resumen en borrador · revisar</span>
                <span v-else-if="a.summaryStatus === 'approved'" class="badge badge-ok">Resumen revisado</span>
                <span class="badge" :class="badge(a.validationStatus)">{{ validationStatuses[a.validationStatus] }}</span>
                <span class="badge">{{ a.questionCount }} preguntas</span>
              </div>
            </article>
          </section>
          <p v-if="current && !articles.length" class="card empty">
            {{ favorites ? 'No hay favoritos todavía. Toque el ♥ de un artículo o sección.' : isGuide ? 'Esta guía aún no tiene secciones.' : 'Esta fuente aún no tiene artículos.' }}
          </p>
        </template>

        <!-- Infracciones -->
        <template v-else>
          <details class="card fine-values" :open="!fineValues.uvb && !fineValues.smldv" data-testid="fine-values">
            <summary>
              <strong>Valores para calcular las multas en pesos</strong>
              <span class="subtle"> · {{ fineValues.uvb || fineValues.smldv ? `año ${ui.settings?.fineValuesYear || 'sin indicar'}` : 'sin indicar' }}</span>
            </summary>
            <p class="hint">
              Cambian cada año. Escriba los valores oficiales del año: el de la <strong>UVB</strong> (unidad de valor básico) y el del
              <strong>salario mínimo diario</strong> (salario mínimo mensual ÷ 30). Aula Digital no los inventa: tómelos de la fuente oficial.
            </p>
            <div class="grid" style="grid-template-columns: 120px 1fr 1fr; align-items: end">
              <label class="field"><span>Año</span><input v-model="valuesForm.year" class="input" placeholder="2026" data-testid="fine-year" /></label>
              <label class="field"><span>Valor de 1 UVB ($)</span><input v-model="valuesForm.uvb" class="input" inputmode="decimal" data-testid="fine-uvb" /></label>
              <label class="field">
                <span>Valor de 1 salario mínimo diario ($)</span><input v-model="valuesForm.smldv" class="input" inputmode="decimal" data-testid="fine-smldv" />
              </label>
            </div>
            <button class="btn btn-primary btn-sm" style="justify-self: start" data-testid="fine-save" @click="saveValues">Guardar valores</button>
          </details>
          <div v-if="current && !search" class="row">
            <span class="spacer" />
            <button class="btn" data-testid="new-infraction" @click="newInfraction"><Plus :size="18" /> Infracción</button>
          </div>
          <article v-for="i in infractions" :key="i.id" class="card law-card" data-testid="infraction-card">
            <div class="row law-card-head">
              <span class="law-chip">{{ i.code }}</span>
              <span v-if="search" class="badge">{{ i.sourceName }}</span>
              <span class="spacer" />
              <button
                class="law-heart"
                :class="{ on: i.favorite }"
                :aria-pressed="i.favorite"
                :aria-label="i.favorite ? 'Quitar de favoritos' : 'Agregar a favoritos'"
                data-testid="infraction-favorite"
                @click="toggleFavorite('infraction', i)"
              >
                <Heart :size="22" :fill="i.favorite ? 'currentColor' : 'none'" />
              </button>
              <button class="btn btn-ghost btn-icon btn-sm" aria-label="Editar" data-testid="infraction-edit" @click="editInfraction(i)"><Pencil :size="16" /></button>
              <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar" @click="removeInfraction(i)"><Trash2 :size="16" /></button>
            </div>
            <div class="row inf-fine">
              <div class="col" style="gap: 2px">
                <strong class="inf-amount" :class="{ muted: infPesos(i) == null }" data-testid="infraction-amount">
                  {{ infPesos(i) != null ? formatPesos(infPesos(i)!) : i.smldv != null || i.uvb != null ? 'Indique los valores del año' : 'Multa sin indicar' }}
                </strong>
                <span class="subtle small" data-testid="infraction-units">{{ fineUnits(i) }}</span>
              </div>
              <span class="spacer" />
              <span class="inf-immo" :class="{ on: i.immobilization }" data-testid="infraction-immobilization">
                <Truck :size="26" /> {{ i.immobilization ? 'Inmovilización del vehículo' : 'No aplica inmovilización' }}
              </span>
            </div>
            <h3 class="inf-title">{{ i.title }}</h3>
            <p v-if="i.legalRefs" class="subtle small" style="margin: 0"><BookText :size="16" style="vertical-align: -3px" /> {{ i.legalRefs }}</p>
            <ArticleBody v-if="infRest(i) || i.modifications" :text="infRest(i)" :modifications="i.modifications" :collapsed="!isOpen(i.id)" />
            <button v-if="isLong(infRest(i))" class="btn btn-ghost btn-sm law-toggle" @click="toggleOpen(i.id)">{{ isOpen(i.id) ? 'Ver menos' : 'Ver todo' }}</button>
            <div v-if="i.explanation" class="inf-explanation" data-testid="infraction-explanation">{{ i.explanation }}</div>
            <div class="row" style="gap: 6px">
              <span class="badge" :class="badge(i.validationStatus)">{{ validationStatuses[i.validationStatus] }}</span>
            </div>
          </article>
          <p v-if="!infractions.length" class="card empty">
            {{
              favorites
                ? 'No hay infracciones favoritas todavía.'
                : 'Aún no hay infracciones. Con «Traer artículos» se separan solas del texto oficial (por ejemplo, «C.11. …»), o agréguelas con «+ Infracción».'
            }}
          </p>
        </template>
      </div>
    </div>

    <Modal v-if="sourceForm" :title="sourceForm.id ? 'Editar fuente' : 'Nueva fuente normativa'" @close="sourceForm = null">
      <label class="field"><span>Nombre oficial</span><input v-model="sourceForm.name" class="input" data-testid="source-name" /></label>
      <label class="field"><span>Emisor (opcional)</span><input v-model="sourceForm.issuer" class="input" placeholder="Ej.: Congreso, Ministerio de Transporte" /></label>
      <label class="field"><span>Dirección web de la fuente oficial</span><input v-model="sourceForm.url" class="input" placeholder="https://" /></label>
      <label class="field"><span>Fecha de consulta</span><input v-model="sourceForm.consultedAt" type="date" class="input" /></label>
      <label class="field"><span>Notas (vigencia, modificaciones…)</span><textarea v-model="sourceForm.notes" class="textarea" /></label>
      <label class="check">
        <input type="checkbox" :checked="sourceForm.validationStatus === 'validated'" @change="sourceForm.validationStatus = ($event.target as HTMLInputElement).checked ? 'validated' : 'pending'" />
        Verifiqué esta fuente contra el texto oficial vigente
      </label>
      <template #footer>
        <button class="btn" @click="sourceForm = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="save-source" @click="saveSource">Guardar</button>
      </template>
    </Modal>

    <Modal
      v-if="articleForm"
      :title="articleForm.kind === 'guide' ? (articleForm.id ? 'Editar sección' : 'Nueva sección') : articleForm.id ? 'Editar artículo' : 'Nuevo artículo'"
      wide
      @close="articleForm = null"
    >
      <div class="grid" style="grid-template-columns: 140px 1fr">
        <label class="field">
          <span>Número</span>
          <input v-model="articleForm.number" class="input" :placeholder="articleForm.kind === 'guide' ? 'Ej.: 2.1.3' : 'Ej.: 55'" data-testid="article-number" />
        </label>
        <label class="field"><span>Título</span><input v-model="articleForm.title" class="input" data-testid="article-title" /></label>
      </div>
      <label class="field">
        <span>Texto o extracto (copiado de la fuente oficial)</span>
        <textarea v-model="articleForm.text" class="textarea" rows="8" data-testid="article-text" />
      </label>
      <label class="field"><span>Capítulo o categoría (opcional)</span><input v-model="articleForm.category" class="input" /></label>
      <label class="field">
        <span>Cómo se actualizó (una nota por línea, tal como lo dice el texto oficial)</span>
        <textarea v-model="articleForm.modifications" class="textarea" rows="2" placeholder="Ej.: Artículo modificado por el artículo … de la Ley … de …" data-testid="article-modifications" />
      </label>
      <label class="check">
        <input type="checkbox" :checked="articleForm.validationStatus === 'validated'" @change="articleForm.validationStatus = ($event.target as HTMLInputElement).checked ? 'validated' : 'pending'" />
        Comparé este texto con la fuente oficial
      </label>
      <template #footer>
        <button class="btn" @click="articleForm = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="save-article" @click="saveArticle">Guardar</button>
      </template>
    </Modal>

    <div v-if="articles.length || infractions.length" class="law-fabs">
      <button class="btn law-fab" data-testid="expand-all" @click="toggleAll"><ChevronsUpDown :size="18" /> {{ allOpen ? 'Contraer' : 'Expandir' }}</button>
      <span class="spacer" />
      <button v-if="scrolled" class="btn btn-primary btn-icon law-fab" aria-label="Ir arriba" data-testid="to-top" @click="toTop"><ArrowUp :size="22" /></button>
    </div>

    <Modal v-if="infForm" :title="infForm.id ? `Editar infracción ${infForm.code}` : 'Nueva infracción'" wide @close="infForm = null">
      <div class="grid" style="grid-template-columns: 120px 1fr">
        <label class="field"><span>Código</span><input v-model="infForm.code" class="input" placeholder="C11" data-testid="inf-code" /></label>
        <label class="field"><span>Descripción</span><input v-model="infForm.title" class="input" data-testid="inf-title" /></label>
      </div>
      <label class="field">
        <span>Texto (copiado de la fuente oficial)</span>
        <textarea v-model="infForm.text" class="textarea" rows="5" data-testid="inf-text" />
      </label>
      <div class="grid" style="grid-template-columns: 1fr 1fr 1fr; align-items: end">
        <label class="field"><span>Multa en salarios mínimos diarios</span><input v-model="infForm.smldv" class="input" inputmode="decimal" placeholder="Ej.: 15" data-testid="inf-smldv" /></label>
        <label class="field"><span>Multa en UVB (si la norma la indica)</span><input v-model="infForm.uvb" class="input" inputmode="decimal" placeholder="Ej.: 52,28" data-testid="inf-uvb" /></label>
        <label class="check" style="padding-bottom: 10px"><input v-model="infForm.immobilization" type="checkbox" data-testid="inf-immobilization" /> Inmovilización del vehículo</label>
      </div>
      <label class="field"><span>Artículos que la respaldan (opcional)</span><input v-model="infForm.legalRefs" class="input" placeholder="Ej.: Ley …: Arts. 30, 55 y 131" data-testid="inf-refs" /></label>
      <label class="field">
        <span>Explicación para los alumnos (opcional)</span>
        <textarea v-model="infForm.explanation" class="textarea" rows="3" placeholder="Con sus palabras: qué es, ejemplos, qué revisar…" data-testid="inf-explanation" />
      </label>
      <label class="field">
        <span>Cómo se actualizó (una nota por línea, tal como lo dice el texto oficial)</span>
        <textarea v-model="infForm.modifications" class="textarea" rows="2" />
      </label>
      <label class="check">
        <input type="checkbox" :checked="infForm.validationStatus === 'validated'" @change="infForm.validationStatus = ($event.target as HTMLInputElement).checked ? 'validated' : 'pending'" />
        Comparé esta infracción con la fuente oficial
      </label>
      <template #footer>
        <button class="btn" @click="infForm = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="inf-save" @click="saveInfraction">Guardar</button>
      </template>
    </Modal>

    <ImportLawDialog
      v-if="importing"
      :sources="sources"
      :initial-query="importQuery"
      :initial-origin="importOrigin"
      @close="importing = false; importOrigin = 'web'"
      @saved="afterImport"
    />
    <UseInClassDialog v-if="useIn" :title="useIn.title" :articles="useIn.articles" @close="useIn = null" />

    <Modal v-if="confirmValidate && current" title="¿Ya comparó todo con el documento oficial?" @close="confirmValidate = false">
      <p>
        Se van a marcar como <strong>validados</strong> «{{ current.name }}» y todo lo que tiene guardado ({{ countLabel(current)
        }}<template v-if="current.infractionCount"> y {{ current.infractionCount }} infracci{{ current.infractionCount === 1 ? 'ón' : 'ones' }}</template
        >). Dejarán de mostrarse como «Pendiente de validación», también en el proyector.
      </p>
      <p class="hint">Hágalo solo si revisó que el texto guardado es el del documento oficial vigente. Después puede cambiar cada uno por separado.</p>
      <template #footer>
        <button class="btn" @click="confirmValidate = false">Todavía no</button>
        <button class="btn btn-primary btn-lg" data-testid="validate-all-confirm" @click="validateAll"><CheckCheck :size="18" /> Sí, ya lo revisé</button>
      </template>
    </Modal>

    <Modal v-if="pdfView" :title="pdfView.title" wide @close="pdfView = null">
      <div style="aspect-ratio: 16/9; border-radius: 10px; overflow: hidden" data-testid="article-pdf-view">
        <AudienceStage v-if="pdfStage" :view="pdfStage" />
      </div>
      <div class="row">
        <button class="btn" :disabled="pdfView.page <= 1" @click="pdfView.page--">Anterior</button>
        <span class="spacer" style="text-align: center" data-testid="article-pdf-page">Página {{ pdfView.page }}<template v-if="pdfView.count"> de {{ pdfView.count }}</template></span>
        <button class="btn" :disabled="!!pdfView.count && pdfView.page >= pdfView.count" @click="pdfView.page++">Siguiente</button>
      </div>
    </Modal>

    <Modal v-if="summaryFor" :title="`Resumen · ${articleLabel(summaryFor) || summaryFor.title}`" wide @close="closeSummary">
      <p class="subtle">{{ summaryFor.sourceName }}</p>
      <div class="field">
        <span>Texto oficial</span>
        <div class="card official-text">{{ summaryFor.text }}</div>
      </div>
      <div class="row">
        <button v-if="aiEnabled" class="btn" :disabled="summaryBusy" data-testid="summary-ai" @click="askAi">
          <Sparkles :size="18" /> {{ summaryBusy ? 'La IA está resumiendo…' : 'Pedir un resumen a la IA' }}
        </button>
        <RouterLink v-else to="/ajustes#ia" class="small">Active la IA gratis (Ollama, en este equipo) para que le proponga un resumen</RouterLink>
      </div>
      <label class="field">
        <span>Resumen en palabras simples (para los alumnos)</span>
        <textarea v-model="summaryText" class="textarea" rows="4" placeholder="Escríbalo usted o pídalo a la IA." data-testid="summary-text" />
      </label>
      <p v-if="summaryFromAi" class="notice notice-warn">Es un borrador de la IA: compárelo con el texto oficial y corríjalo si hace falta.</p>
      <label class="check">
        <input v-model="summaryReviewed" type="checkbox" data-testid="summary-reviewed" />
        Revisé el resumen: dice lo mismo que el artículo. <span class="subtle">(Solo así se muestra en el proyector.)</span>
      </label>
      <template #footer>
        <button class="btn" @click="closeSummary">Cancelar</button>
        <button class="btn btn-primary" data-testid="summary-save" @click="saveSummary">Guardar resumen</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
/* Cabecera de la fuente: el nombre no se aprieta; las etiquetas y los botones bajan si no caben. */
.source-head {
  flex-wrap: wrap;
  align-items: flex-start;
}
.source-title {
  flex: 1 1 340px;
  min-width: 0;
}
.source-actions {
  flex-wrap: wrap;
  justify-content: flex-end;
}
.law-tabs {
  position: sticky;
  top: 0;
  z-index: 3;
  background: var(--bg);
  padding: 6px 0;
}
.law-group {
  position: sticky;
  top: 52px;
  z-index: 2;
  margin: 6px 0 0;
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--border);
  text-transform: uppercase;
  letter-spacing: 0.02em;
  font-size: 15px;
}
.law-group-row {
  position: sticky;
  top: 52px;
  z-index: 2;
  display: flex;
  align-items: stretch;
  gap: 8px;
  margin: 6px 0 0;
}
.law-group-row .law-group {
  position: static;
  margin: 0;
  flex: 1;
  min-width: 0;
}
.law-group-use {
  flex: none;
  white-space: nowrap;
  background: var(--surface);
}
.law-group--fold {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  font: inherit;
  font-size: 15px;
  font-weight: 700;
  color: inherit;
  text-align: left;
  cursor: pointer;
}
.law-group--fold:hover {
  border-color: var(--blue-600);
}
.law-group-count {
  font-weight: 400;
  text-transform: none;
  letter-spacing: 0;
  color: var(--subtle);
  white-space: nowrap;
}
.law-card {
  display: grid;
  gap: 10px;
  padding: 16px 18px;
  font-size: 16px;
  line-height: 1.55;
}
.law-card-head {
  gap: 8px;
}
.law-chip {
  background: #0f766e;
  color: #fff;
  font-weight: 700;
  border-radius: 10px;
  padding: 4px 12px;
  font-size: 17px;
}
.law-heart {
  border: 0;
  background: none;
  cursor: pointer;
  color: var(--subtle);
  padding: 4px;
  border-radius: 8px;
  display: inline-flex;
}
.law-heart.on {
  color: #ef4444;
}
.law-title {
  margin: 0;
  text-transform: uppercase;
  font-size: 18px;
  letter-spacing: 0.01em;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--border);
}
.law-toggle {
  justify-self: start;
}
.inf-fine {
  align-items: center;
  gap: 12px;
}
.inf-amount {
  font-size: 22px;
  color: #dc2626;
}
.inf-amount.muted {
  color: var(--subtle);
  font-size: 16px;
}
.inf-immo {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--subtle);
  font-weight: 600;
}
.inf-immo.on {
  color: #b45309;
}
.inf-title {
  margin: 0;
  font-size: 18px;
}
.inf-explanation {
  background: var(--blue-50);
  border-radius: 10px;
  padding: 10px 12px;
  white-space: pre-wrap;
}
.fine-values summary {
  cursor: pointer;
}
.fine-values[open] {
  display: grid;
  gap: 10px;
}
.law-fabs {
  position: sticky;
  bottom: 16px;
  display: flex;
  pointer-events: none;
  margin-top: 12px;
  z-index: 4;
}
.law-fab {
  pointer-events: auto;
  box-shadow: var(--shadow-lg);
}
.article-summary {
  background: var(--blue-50);
  border-radius: 10px;
  padding: 8px 10px;
}
.official-text {
  white-space: pre-wrap;
  max-height: 200px;
  overflow: auto;
  font-size: 15px;
  padding: 12px 14px;
}
</style>
