<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { Download, Info, MessageSquareText, Pencil, Plus, Scale, Sparkles, Trash2 } from 'lucide-vue-next'
import type { ArticleInput, LegalArticle, LegalSource, SourceInput, ValidationStatus } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { validationStatuses } from '@/texts/es'
import Modal from '@/components/Modal.vue'
import ImportLawDialog from '@/components/ImportLawDialog.vue'

const ui = useUi()
const sources = ref<LegalSource[]>([])
const sourceId = ref<string | null>(null)
const articles = ref<LegalArticle[]>([])
const search = ref('')
const sourceForm = ref<(SourceInput & { id: string | null }) | null>(null)
const articleForm = ref<(ArticleInput & { id: string | null }) | null>(null)

async function loadSources() {
  sources.value = (await ui.attempt(() => api.legal.sources())) ?? []
  if (!sourceId.value && sources.value.length) sourceId.value = sources.value[0].id
}
async function loadArticles() {
  articles.value = (await ui.attempt(() => api.legal.articles({ sourceId: search.value ? null : sourceId.value, search: search.value || null }))) ?? []
}
const route = useRoute()
onMounted(async () => {
  await loadSources()
  await loadArticles()
  // Desde el asistente: «Buscar y guardar artículos» abre «Traer artículos» con lo que escribió.
  const q = route.query.traer
  if (typeof q === 'string' && q) {
    importQuery.value = q === '1' ? '' : q
    importing.value = true
  }
})
watch(sourceId, loadArticles)
let t: number | undefined
watch(search, () => {
  window.clearTimeout(t)
  t = window.setTimeout(loadArticles, 200)
})

const current = computed(() => sources.value.find((s) => s.id === sourceId.value) ?? null)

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
  articleForm.value = { id: null, sourceId: sourceId.value, number: '', title: '', text: '', category: '', validationStatus: 'pending' }
}
function editArticle(a: LegalArticle) {
  articleForm.value = { id: a.id, sourceId: a.sourceId, number: a.number, title: a.title, text: a.text, category: a.category, validationStatus: a.validationStatus }
}
async function saveArticle() {
  const f = articleForm.value
  if (!f) return
  const { id, ...input } = f
  if (await ui.attempt(() => (id ? api.legal.updateArticle(id, input) : api.legal.createArticle(input)))) {
    articleForm.value = null
    await loadSources()
    await loadArticles()
  }
}
async function removeArticle(a: LegalArticle) {
  if ((await ui.attempt(() => api.legal.removeArticle(a.id))) === undefined) return
  await loadArticles()
  ui.toast('Artículo enviado a la papelera.', 'info', { label: 'Deshacer', run: async () => { await api.trash.restore('legal_articles', a.id); await loadArticles() } })
}

const badge = (v: ValidationStatus) => (v === 'validated' ? 'badge-ok' : 'badge-warn')

// ---------- Traer artículos ----------
const importing = ref(false)
const importQuery = ref('')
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
        texto que pegue) y usted elige qué artículos guardar. Todo queda como <strong>«Pendiente de validación»</strong> hasta que lo compare con el texto
        oficial.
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
          <Scale :size="18" />
          <span class="spacer">
            <strong>{{ s.name }}</strong><br />
            <span class="subtle">{{ s.articleCount }} artículos</span>
          </span>
          <span class="badge" :class="badge(s.validationStatus)">{{ s.validationStatus === 'validated' ? '✓' : '!' }}</span>
        </button>
        <p v-if="!sources.length" class="subtle">Agregue la primera fuente, por ejemplo el código o la ley de tránsito vigente.</p>
      </div>

      <div class="col">
        <div v-if="current && !search" class="card">
          <div class="row">
            <div class="spacer">
              <h2>{{ current.name }}</h2>
              <p class="subtle">
                {{ current.issuer || 'Emisor sin indicar' }}<span v-if="current.consultedAt"> · consultada el {{ current.consultedAt }}</span>
              </p>
              <a v-if="current.url" :href="current.url" class="small" target="_blank" rel="noreferrer">{{ current.url }}</a>
            </div>
            <span class="badge" :class="badge(current.validationStatus)">{{ validationStatuses[current.validationStatus] }}</span>
            <button class="btn btn-sm" @click="editSource(current)"><Pencil :size="16" /> Editar</button>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar fuente" @click="removeSource(current)"><Trash2 :size="16" /></button>
            <button class="btn btn-primary" data-testid="new-article" @click="newArticle"><Plus :size="18" /> Artículo</button>
          </div>
        </div>
        <div v-for="a in articles" :key="a.id" class="card" style="padding: 14px 16px" data-testid="article-card">
          <div class="row" style="align-items: flex-start">
            <div class="spacer col" style="gap: 4px">
              <strong>{{ a.number ? `Artículo ${a.number}` : '' }}<span v-if="a.number && a.title"> · </span>{{ a.title }}</strong>
              <p class="small muted" style="white-space: pre-wrap; max-height: 4.5em; overflow: hidden">{{ a.text }}</p>
              <div v-if="a.summary" class="article-summary" data-testid="article-summary-text">
                <strong class="small">En palabras simples:</strong> <span class="small">{{ a.summary }}</span>
              </div>
              <div class="row" style="gap: 6px">
                <span v-if="a.summaryStatus === 'draft'" class="badge badge-warn">Resumen en borrador · revisar</span>
                <span v-else-if="a.summaryStatus === 'approved'" class="badge badge-ok">Resumen revisado</span>
                <span class="badge" :class="badge(a.validationStatus)">{{ validationStatuses[a.validationStatus] }}</span>
                <span v-if="search" class="badge">{{ a.sourceName }}</span>
                <span v-if="a.category" class="badge badge-blue">{{ a.category }}</span>
                <span class="badge">{{ a.questionCount }} preguntas</span>
              </div>
            </div>
            <button class="btn btn-sm" data-testid="article-summary" @click="openSummary(a)">
              <MessageSquareText :size="16" /> {{ a.summary ? 'Resumen' : 'Resumir' }}
            </button>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Editar" @click="editArticle(a)"><Pencil :size="16" /></button>
            <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar" @click="removeArticle(a)"><Trash2 :size="16" /></button>
          </div>
        </div>
        <p v-if="current && !articles.length" class="card empty">Esta fuente aún no tiene artículos.</p>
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

    <Modal v-if="articleForm" :title="articleForm.id ? 'Editar artículo' : 'Nuevo artículo'" wide @close="articleForm = null">
      <div class="grid" style="grid-template-columns: 140px 1fr">
        <label class="field"><span>Número</span><input v-model="articleForm.number" class="input" placeholder="Ej.: 55" data-testid="article-number" /></label>
        <label class="field"><span>Título</span><input v-model="articleForm.title" class="input" data-testid="article-title" /></label>
      </div>
      <label class="field">
        <span>Texto o extracto (copiado de la fuente oficial)</span>
        <textarea v-model="articleForm.text" class="textarea" rows="8" data-testid="article-text" />
      </label>
      <label class="field"><span>Categoría (opcional)</span><input v-model="articleForm.category" class="input" /></label>
      <label class="check">
        <input type="checkbox" :checked="articleForm.validationStatus === 'validated'" @change="articleForm.validationStatus = ($event.target as HTMLInputElement).checked ? 'validated' : 'pending'" />
        Comparé este texto con la fuente oficial
      </label>
      <template #footer>
        <button class="btn" @click="articleForm = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="save-article" @click="saveArticle">Guardar</button>
      </template>
    </Modal>

    <ImportLawDialog v-if="importing" :sources="sources" :initial-query="importQuery" @close="importing = false" @saved="afterImport" />

    <Modal v-if="summaryFor" :title="`Resumen · ${summaryFor.number ? `Artículo ${summaryFor.number}` : summaryFor.title}`" wide @close="closeSummary">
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
