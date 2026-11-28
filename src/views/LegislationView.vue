<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { Info, Pencil, Plus, Scale, Trash2 } from 'lucide-vue-next'
import type { ArticleInput, LegalArticle, LegalSource, SourceInput, ValidationStatus } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { validationStatuses } from '@/texts/es'
import Modal from '@/components/Modal.vue'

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
onMounted(async () => {
  await loadSources()
  await loadArticles()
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
      <button class="btn btn-primary btn-lg" data-testid="new-source" @click="newSource"><Plus :size="20" /> Nueva fuente</button>
    </div>

    <div class="notice">
      <Info :size="20" class="icon" />
      <span>
        Aula Digital no trae legislación incluida ni la descarga de otros sitios. Copie los textos desde la fuente oficial e indique de dónde
        provienen. Lo que no esté verificado queda como <strong>«Pendiente de validación»</strong>.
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
              <div class="row" style="gap: 6px">
                <span class="badge" :class="badge(a.validationStatus)">{{ validationStatuses[a.validationStatus] }}</span>
                <span v-if="search" class="badge">{{ a.sourceName }}</span>
                <span v-if="a.category" class="badge badge-blue">{{ a.category }}</span>
                <span class="badge">{{ a.questionCount }} preguntas</span>
              </div>
            </div>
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
  </div>
</template>
