<script setup lang="ts">
// «Traer artículos»: desde la página o el PDF oficial, o pegando el texto. La aplicación
// los separa, el profesor elige cuáles guardar (y puede recortarlos) y quedan
// «Pendiente de validación» hasta que los compare con el texto oficial.
import { computed, ref } from 'vue'
import { ClipboardPaste, FileText, Globe, Search } from 'lucide-vue-next'
import type { ArticleDraft, InfractionDraft, LegalSource } from '@shared/types'
import { fineUnits } from '@/lib/fines'
import { platform } from '@shared/platform'
import { extractDocumentText } from '@shared/pdf'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import Modal from './Modal.vue'

const props = defineProps<{ sources: LegalSource[]; initialQuery?: string }>()
const emit = defineEmits<{ close: []; saved: [sourceId: string] }>()
const ui = useUi()

type Origin = 'web' | 'pdf' | 'paste'
interface Row extends ArticleDraft {
  key: number
  selected: boolean
  editing: boolean
}

const origin = ref<Origin>('web')
const query = ref(props.initialQuery ?? '')
const url = ref('')
const pasted = ref('')
const busy = ref('')
const rows = ref<Row[] | null>(null)
interface InfRow extends InfractionDraft {
  key: number
  selected: boolean
}
const infRows = ref<InfRow[]>([])
const tab = ref<'articles' | 'infractions'>('articles')
const filter = ref('')
const target = ref<string>('__new')
const newName = ref('')
const newUrl = ref('')
const LIMIT = 200

function searchWeb() {
  const q = query.value.trim()
  if (!q) return ui.toast('Escriba qué norma busca (por ejemplo, «ley de tránsito»).', 'error')
  platform.openExternal(`https://www.google.com/search?q=${encodeURIComponent(`${q} texto oficial`)}`)
}

async function withBusy(label: string, fn: () => Promise<void>) {
  busy.value = label
  try {
    await fn()
  } catch (e) {
    ui.error(e)
  } finally {
    busy.value = ''
  }
}

async function showDrafts(text: string, name: string, sourceUrl = '') {
  const drafts = await api.legal.parse(text)
  const infs = await api.legal.parseInfractions(text)
  infRows.value = infs.map((d, i) => ({ ...d, key: i, selected: false }))
  rows.value = drafts.map((d, i) => ({ ...d, key: i, selected: false, editing: false }))
  tab.value = 'articles'
  newName.value = name
  newUrl.value = sourceUrl
  // Si ya trajo artículos de esta misma dirección, se agregan a esa fuente.
  const same = sourceUrl ? props.sources.find((s) => s.url === sourceUrl) : undefined
  target.value = same ? same.id : '__new'
}

async function fromPdfResource(resourceId: string, name: string, sourceUrl = '') {
  const text = await extractDocumentText(resourceId, (p, n) => (busy.value = `Leyendo el PDF… página ${p} de ${n}`))
  await showDrafts(text, name, sourceUrl)
}

function fetchUrl() {
  if (!url.value.trim()) return ui.toast('Pegue la dirección de la página o del PDF oficial.', 'error')
  withBusy('Trayendo el documento…', async () => {
    const r = await api.legal.fetchUrl(url.value.trim())
    if (r.kind === 'pdf' && r.resourceId) await fromPdfResource(r.resourceId, r.title, r.url)
    else await showDrafts(r.text, r.title, r.url)
  })
}

function pickPdf() {
  withBusy('Abriendo el PDF…', async () => {
    const paths = await platform.pickFiles([{ name: 'PDF', extensions: ['pdf'] }], false)
    if (!paths.length) return
    const [r] = await api.resources.import(paths)
    if (!r?.resource) throw new Error(r?.error ?? 'No se pudo abrir el PDF.')
    if (r.resource.kind !== 'pdf') throw new Error('Elija un archivo PDF.')
    await fromPdfResource(r.resource.id, r.resource.title)
  })
}

function splitPasted() {
  if (!pasted.value.trim()) return ui.toast('Pegue el texto copiado de la fuente oficial.', 'error')
  withBusy('Separando artículos…', () => showDrafts(pasted.value, ''))
}

const filtered = computed(() => {
  const f = filter.value.trim().toLowerCase()
  const list = rows.value ?? []
  if (!f) return list
  return list.filter((r) => `${r.number} ${r.title} ${r.text} ${r.category} ${r.modifications}`.toLowerCase().includes(f))
})
const shown = computed(() => filtered.value.slice(0, LIMIT))
const infFiltered = computed(() => {
  const f = filter.value.trim().toLowerCase().replace(/[.\s]/g, '')
  if (!f) return infRows.value
  return infRows.value.filter((r) => `${r.code} ${r.text}`.toLowerCase().replace(/[.\s]/g, '').includes(f))
})
const selectedArticles = computed(() => (rows.value ?? []).filter((r) => r.selected).length)
const selectedInfractions = computed(() => infRows.value.filter((r) => r.selected).length)
const selectedCount = computed(() => selectedArticles.value + selectedInfractions.value)
const saveLabel = computed(() => {
  const parts = []
  if (selectedArticles.value) parts.push(`${selectedArticles.value} artículo${selectedArticles.value === 1 ? '' : 's'}`)
  if (selectedInfractions.value) parts.push(`${selectedInfractions.value} infracci${selectedInfractions.value === 1 ? 'ón' : 'ones'}`)
  return parts.length ? `Guardar ${parts.join(' y ')}` : 'Guardar'
})

function selectAll(value: boolean) {
  if (tab.value === 'infractions') for (const r of infFiltered.value) r.selected = value
  else for (const r of filtered.value) r.selected = value
}

function save() {
  const chosen = (rows.value ?? []).filter((r) => r.selected)
  const chosenInf = infRows.value.filter((r) => r.selected)
  if (!chosen.length && !chosenInf.length) return ui.toast('Marque lo que quiere guardar.', 'error')
  if (target.value === '__new' && !newName.value.trim()) return ui.toast('Escriba el nombre oficial de la norma.', 'error')
  withBusy('Guardando…', async () => {
    let tgt: { sourceId: string | null; newSource: import('@shared/types').SourceInput | null } =
      target.value === '__new'
        ? {
            sourceId: null,
            newSource: { name: newName.value, issuer: '', url: newUrl.value, consultedAt: new Date().toISOString().slice(0, 10), notes: '', validationStatus: 'pending' },
          }
        : { sourceId: target.value, newSource: null }
    let sourceId = target.value
    let articles = 0
    let infractions = 0
    if (chosen.length) {
      const r = await api.legal.importArticles(
        tgt,
        chosen.map(({ number, title, text, category, modifications }) => ({ number, title, text, category, modifications })),
      )
      articles = r.count
      sourceId = r.sourceId
      tgt = { sourceId: r.sourceId, newSource: null }
    }
    if (chosenInf.length) {
      const r = await api.legal.importInfractions(
        tgt,
        chosenInf.map(({ code, title, text, smldv, uvb, immobilization, modifications }) => ({ code, title, text, smldv, uvb, immobilization, modifications })),
      )
      infractions = r.count
      sourceId = r.sourceId
    }
    const parts = []
    if (articles) parts.push(articles === 1 ? '1 artículo' : `${articles} artículos`)
    if (infractions) parts.push(infractions === 1 ? '1 infracción' : `${infractions} infracciones`)
    const one = articles + infractions === 1
    ui.toast(
      `Se ${one ? 'guardó' : 'guardaron'} ${parts.join(' y ')}. ${one ? 'Queda' : 'Quedan'} «Pendiente de validación» hasta que ${one ? 'lo' : 'los'} compare con el texto oficial.`,
      'ok',
      undefined,
      6000,
    )
    emit('saved', sourceId)
    emit('close')
  })
}

const heading = (r: ArticleDraft) => [r.number ? `Artículo ${r.number}` : '', r.title].filter(Boolean).join(' · ')
</script>

<template>
  <Modal title="Traer artículos" wide @close="emit('close')">
    <!-- Paso 1: de dónde -->
    <template v-if="!rows">
      <div class="chips" role="tablist">
        <button class="chip" :aria-pressed="origin === 'web'" data-testid="law-origin-web" @click="origin = 'web'"><Globe :size="16" /> Desde Internet</button>
        <button class="chip" :aria-pressed="origin === 'pdf'" data-testid="law-origin-pdf" @click="origin = 'pdf'"><FileText :size="16" /> Desde un PDF</button>
        <button class="chip" :aria-pressed="origin === 'paste'" data-testid="law-origin-paste" @click="origin = 'paste'"><ClipboardPaste :size="16" /> Pegar texto</button>
      </div>

      <div v-if="origin === 'web'" class="col" style="margin-top: 14px">
        <label class="field">
          <span>1. Busque la norma en Internet</span>
          <div class="row">
            <input v-model="query" class="input spacer" placeholder="Ej.: ley de tránsito y seguridad vial" data-testid="law-query" @keydown.enter="searchWeb" />
            <button class="btn" data-testid="law-search" @click="searchWeb"><Search :size="18" /> Buscar en Internet</button>
          </div>
        </label>
        <p class="hint">
          Se abre el navegador. Elija la página <strong>oficial</strong> (gaceta o registro oficial, congreso o ministerio). Transiteca y otros servicios de
          suscripción no se pueden copiar.
        </p>
        <label class="field">
          <span>2. Copie la dirección de esa página o de su PDF y péguela aquí</span>
          <div class="row">
            <input v-model="url" class="input spacer" placeholder="https://…" data-testid="law-url" @keydown.enter="fetchUrl" />
            <button class="btn btn-primary" :disabled="!!busy" data-testid="law-fetch" @click="fetchUrl">Traer</button>
          </div>
        </label>
      </div>

      <div v-else-if="origin === 'pdf'" class="col" style="margin-top: 14px">
        <p>Elija el PDF oficial de la norma (por ejemplo, el que descargó de la página del gobierno). No necesita Internet.</p>
        <p class="hint">El PDF también queda en Materiales, por si quiere proyectar sus páginas.</p>
        <div><button class="btn btn-primary btn-lg" :disabled="!!busy" data-testid="law-pick-pdf" @click="pickPdf"><FileText :size="20" /> Elegir el PDF</button></div>
      </div>

      <div v-else class="col" style="margin-top: 14px">
        <label class="field">
          <span>Pegue el texto copiado de la fuente oficial (puede ser la norma completa)</span>
          <textarea v-model="pasted" class="textarea" rows="10" placeholder="Artículo 1.- …" data-testid="law-paste" />
        </label>
        <div><button class="btn btn-primary" :disabled="!!busy" data-testid="law-split" @click="splitPasted">Separar en artículos</button></div>
      </div>

      <p v-if="busy" class="notice" style="margin-top: 14px">{{ busy }}</p>
    </template>

    <!-- Paso 2: elegir -->
    <template v-else>
      <p v-if="!rows.length && !infRows.length" class="notice notice-warn" data-testid="law-none">
        No se encontraron artículos («Artículo 1.-», «Art. 2.», …). Pruebe con el PDF oficial o pegue el texto.
      </p>
      <template v-else>
        <div class="row">
          <p class="spacer" data-testid="law-found">
            Se encontraron <strong>{{ rows.length }}</strong> artículos<template v-if="infRows.length">
              y <strong>{{ infRows.length }}</strong> infracciones</template
            >. Marque los que quiere guardar. Con «Recortar» puede quedarse solo con una parte del texto.
          </p>
        </div>
        <div v-if="infRows.length" class="chips" role="tablist">
          <button class="chip" :aria-pressed="tab === 'articles'" data-testid="law-tab-articles" @click="tab = 'articles'">Artículos ({{ rows.length }})</button>
          <button class="chip" :aria-pressed="tab === 'infractions'" data-testid="law-tab-infractions" @click="tab = 'infractions'">
            Infracciones ({{ infRows.length }})
          </button>
        </div>
        <div class="grid grid-2">
          <label class="field">
            <span>Guardar en</span>
            <select v-model="target" class="select" data-testid="law-target">
              <option value="__new">Una fuente nueva</option>
              <option v-for="s in sources" :key="s.id" :value="s.id">{{ s.name }}</option>
            </select>
          </label>
          <label v-if="target === '__new'" class="field">
            <span>Nombre oficial de la norma</span>
            <input v-model="newName" class="input" placeholder="Ej.: Ley de Tránsito (nombre oficial)" data-testid="law-source-name" />
          </label>
        </div>
        <div class="row">
          <input v-model="filter" class="input spacer" placeholder="Buscar por número o palabra (ej.: peatón, 45, semáforo)…" data-testid="law-filter" />
          <button class="btn btn-sm" data-testid="law-select-all" @click="selectAll(true)">Marcar {{ filter ? 'los encontrados' : 'todos' }}</button>
          <button class="btn btn-sm" @click="selectAll(false)">Ninguno</button>
        </div>
        <div v-if="tab === 'infractions'" class="list law-list">
          <label v-for="r in infFiltered" :key="r.key" class="list-item" style="align-items: flex-start" data-testid="law-inf-row">
            <input v-model="r.selected" type="checkbox" class="law-check" :aria-label="`Elegir ${r.code}`" />
            <div class="spacer col" style="gap: 4px; min-width: 0">
              <strong>{{ r.code }} · {{ r.title }}</strong>
              <span class="row" style="gap: 6px">
                <span v-if="r.smldv != null || r.uvb != null" class="badge badge-blue">{{ fineUnits(r) }}</span>
                <span v-if="r.immobilization" class="badge badge-warn">Inmovilización</span>
              </span>
              <p v-if="r.text !== r.title" class="small muted law-preview">{{ r.text }}</p>
            </div>
          </label>
        </div>
        <div v-else class="list law-list">
          <div v-for="r in shown" :key="r.key" class="list-item" style="align-items: flex-start" data-testid="law-row">
            <input v-model="r.selected" type="checkbox" class="law-check" :aria-label="`Elegir ${heading(r)}`" />
            <div class="spacer col" style="gap: 4px; min-width: 0">
              <template v-if="!r.editing">
                <strong>{{ heading(r) }}</strong>
                <p v-for="(m, i) in r.modifications.split('\n').filter(Boolean)" :key="i" class="small law-mod" data-testid="law-row-mod">{{ m }}</p>
                <p class="small muted law-preview">{{ r.text }}</p>
              </template>
              <template v-else>
                <div class="grid" style="grid-template-columns: 110px minmax(0, 1fr)">
                  <input v-model="r.number" class="input" aria-label="Número" />
                  <input v-model="r.title" class="input" aria-label="Título" placeholder="Título (opcional)" />
                </div>
                <textarea v-model="r.text" class="textarea" rows="5" aria-label="Texto" data-testid="law-row-text" />
              </template>
              <span v-if="r.category" class="badge badge-blue" style="justify-self: start">{{ r.category }}</span>
            </div>
            <button class="btn btn-sm btn-ghost" data-testid="law-row-edit" @click="r.editing = !r.editing">{{ r.editing ? 'Listo' : 'Recortar' }}</button>
          </div>
        </div>
        <p v-if="filtered.length > LIMIT" class="subtle">Se muestran {{ LIMIT }} de {{ filtered.length }}. Use la búsqueda para encontrar el que necesita.</p>
        <p class="notice">Todo lo que se trae así queda <strong>«Pendiente de validación»</strong> hasta que usted lo compare con el texto oficial vigente.</p>
      </template>
    </template>

    <template #footer>
      <button v-if="rows" class="btn" @click="rows = null">Atrás</button>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button v-if="rows && (rows.length || infRows.length)" class="btn btn-primary btn-lg" :disabled="!!busy || !selectedCount" data-testid="law-save" @click="save">
        {{ saveLabel }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.law-list {
  max-height: 46vh;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 4px 8px;
}
.law-check {
  width: 20px;
  height: 20px;
  margin-top: 3px;
  flex: 0 0 auto;
}
.law-mod {
  margin: 0;
  padding: 2px 8px;
  border-left: 3px solid #ea580c;
  background: rgba(234, 88, 12, 0.1);
  border-radius: 4px;
}
.law-preview {
  white-space: pre-wrap;
  max-height: 3em;
  overflow: hidden;
}
</style>
