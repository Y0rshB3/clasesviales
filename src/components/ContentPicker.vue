<script setup lang="ts">
// Elegir materiales, preguntas o artículos para agregar a una parte de la clase.
import { computed, onMounted, ref, watch } from 'vue'
import { ChevronDown, ChevronRight, ClipboardPaste, FileText, Image, Link, Plus, Presentation, Upload, Video } from 'lucide-vue-next'
import type { ItemType, LegalArticle, LegalSource, Question, Resource, TagCount } from '@shared/types'
import { formatDuration } from '@shared/format'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { resourceKinds, validationStatuses } from '@/texts/es'
import Modal from './Modal.vue'
import { articleName } from '@shared/lawFormat'
import { byTopic, entriesLabel, excerpt, matchExcerpt, pagesLabel, topicKey, type MatchExcerpt, type Topic } from '@/lib/dictionary'
import QuestionEditor from './QuestionEditor.vue'
import LinkDialog from './LinkDialog.vue'
import PasteQuestionsDialog from './PasteQuestionsDialog.vue'

const props = defineProps<{ initialTab: ItemType; blockTitle: string }>()
const emit = defineEmits<{ close: []; add: [type: ItemType, ids: string[]] }>()
const ui = useUi()
const { pickAndImport } = useImport()

const tab = ref<ItemType>(props.initialTab)
const search = ref('')
const selected = ref<string[]>([])
const resources = ref<Resource[]>([])
const tags = ref<TagCount[]>([])
const tag = ref<string | null>(null)
const questions = ref<Question[]>([])
const articles = ref<LegalArticle[]>([])
/** Fuentes de Normativa. `sourceId` vacío: todas. */
const sources = ref<LegalSource[]>([])
const sourceId = ref<string | null>(null)
const sourcesLoaded = ref(false)
const creating = ref(false)
const pasting = ref(false)
const addingLink = ref(false)

async function load() {
  const s = search.value || undefined
  if (tab.value === 'resource') {
    resources.value = (await ui.attempt(() => api.resources.list({ search: s, tag: tag.value }))) ?? []
    if (!tags.value.length) tags.value = (await ui.attempt(() => api.resources.tags())) ?? []
  }
  if (tab.value === 'question') questions.value = (await ui.attempt(() => api.questions.list({ search: s, status: 'approved' }))) ?? []
  if (tab.value === 'article') {
    if (!sourcesLoaded.value) {
      sources.value = ((await ui.attempt(() => api.legal.sources())) ?? []).filter((x) => x.articleCount > 0)
      // Empieza en el manual (la guía de estudio), que es lo que se consulta como un diccionario.
      sourceId.value = sources.value.length > 1 ? (sources.value.find((x) => x.kind === 'guide')?.id ?? null) : null
      sourcesLoaded.value = true
    }
    articles.value = (await ui.attempt(() => api.legal.articles({ search: s, sourceId: sourceId.value ?? undefined }))) ?? []
  }
}
onMounted(load)
watch(tab, () => {
  selected.value = []
  load()
})
watch(tag, load)
watch(sourceId, () => {
  if (sourcesLoaded.value) load()
})
let timer: number | undefined
watch(search, () => {
  window.clearTimeout(timer)
  timer = window.setTimeout(load, 200)
})

function toggle(id: string) {
  selected.value = selected.value.includes(id) ? selected.value.filter((x) => x !== id) : [...selected.value, id]
}

async function importNew() {
  const added = await pickAndImport()
  if (added.length) emit('add', 'resource', added.map((r) => r.id))
}

/** Un enlace nuevo (video o página web) queda en Materiales y entra de una vez a la parte. */
function onLinkSaved(r: Resource) {
  addingLink.value = false
  emit('add', 'resource', [r.id])
}

function onCreated(ids: string[]) {
  creating.value = false
  pasting.value = false
  if (ids.length) emit('add', 'question', ids)
}

// ---------- Normativa y manual, como un diccionario: por temas, con un adelanto y su página ----------
type ArticleTopic = Topic<LegalArticle>
const topics = computed<ArticleTopic[]>(() => byTopic(articles.value))
/** Con muchas entradas, los temas llegan cerrados; al buscar se ve todo. */
const FOLD_FROM = 12
const foldable = computed(() => !search.value.trim() && topics.value.length > 1 && articles.value.length >= FOLD_FROM)
const openTopics = ref(new Set<string>())
const topicOpen = (t: ArticleTopic) => !foldable.value || openTopics.value.has(topicKey(t))
function toggleTopic(t: ArticleTopic) {
  const next = new Set(openTopics.value)
  const k = topicKey(t)
  if (next.has(k)) next.delete(k)
  else next.add(k)
  openTopics.value = next
}
const topicAllSelected = (t: ArticleTopic) => t.items.every((a) => selected.value.includes(a.id))
/** «Usar todo el tema»: entran todas sus entradas, en el orden del documento. */
function toggleTopicAll(t: ArticleTopic) {
  const ids = t.items.map((a) => a.id)
  if (topicAllSelected(t)) selected.value = selected.value.filter((id) => !ids.includes(id))
  else selected.value = [...selected.value, ...ids.filter((id) => !selected.value.includes(id))]
}
const topicInfo = (t: ArticleTopic) => [entriesLabel(t.items), pagesLabel(t.items)].filter(Boolean).join(' · ')
const showSource = computed(() => !sourceId.value && sources.value.length > 1)
/** Al buscar, el adelanto es el trozo donde aparece la palabra. */
const hits = computed(() => {
  const q = search.value.trim()
  const out = new Map<string, MatchExcerpt>()
  if (!q) return out
  for (const a of articles.value) {
    const h = matchExcerpt(a.text, q)
    if (h) out.set(a.id, h)
  }
  return out
})

const icon = (r: Resource) => ({ pdf: Presentation, video: Video, image: Image, link: Link, slides: Presentation })[r.kind]
const count = computed(() => selected.value.length)
</script>

<template>
  <Modal :title="`Agregar a «${blockTitle}»`" wide @close="emit('close')">
    <div class="chips" role="tablist">
      <button class="chip" role="tab" :aria-pressed="tab === 'resource'" @click="tab = 'resource'">Materiales</button>
      <button class="chip" role="tab" :aria-pressed="tab === 'question'" data-testid="tab-questions" @click="tab = 'question'">Preguntas</button>
      <button class="chip" role="tab" :aria-pressed="tab === 'article'" data-testid="tab-articles-pick" @click="tab = 'article'">Manual y normativa</button>
    </div>
    <div class="row">
      <input
        v-model="search"
        class="input spacer"
        :placeholder="tab === 'article' ? 'Buscar una palabra o un tema (por ejemplo, glorieta)…' : 'Buscar…'"
        aria-label="Buscar"
        data-testid="picker-search"
      />
      <template v-if="tab === 'resource'">
        <button class="btn" data-testid="picker-import" @click="importNew"><Upload :size="18" /> Agregar archivos nuevos</button>
        <button class="btn" data-testid="picker-link" @click="addingLink = true"><Link :size="18" /> Agregar enlace</button>
      </template>
      <template v-if="tab === 'question'">
        <button class="btn" @click="creating = true"><Plus :size="18" /> Crear pregunta</button>
        <button class="btn" @click="pasting = true"><ClipboardPaste :size="18" /> Pegar preguntas</button>
      </template>
    </div>

    <div v-if="tab === 'resource' && tags.length" class="chips" data-testid="picker-tags">
      <span class="subtle">Temas:</span>
      <button class="chip" :aria-pressed="tag === null" @click="tag = null">Todos los temas</button>
      <button v-for="t in tags" :key="t.tag" class="chip" :aria-pressed="tag === t.tag" @click="tag = tag === t.tag ? null : t.tag">{{ t.tag }}</button>
    </div>
    <div v-if="tab === 'article' && sources.length > 1" class="chips" data-testid="picker-sources">
      <span class="subtle">Buscar en:</span>
      <button v-for="x in sources" :key="x.id" class="chip pick-source" :aria-pressed="sourceId === x.id" :title="x.name" @click="sourceId = x.id">{{ x.name }}</button>
      <button class="chip" :aria-pressed="sourceId === null" @click="sourceId = null">Todo</button>
    </div>
    <div class="list" style="max-height: 46vh; overflow: auto">
      <template v-if="tab === 'resource'">
        <label v-for="r in resources" :key="r.id" class="list-item clickable check">
          <input type="checkbox" :checked="selected.includes(r.id)" @change="toggle(r.id)" />
          <component :is="icon(r)" :size="20" />
          <span class="spacer">
            <strong>{{ r.title }}</strong>
            <span class="subtle">
              · {{ resourceKinds[r.kind] }}<span v-if="r.pageCount"> · {{ r.pageCount }} páginas</span
              ><span v-if="r.durationS"> · {{ formatDuration(r.durationS) }}</span>
            </span>
            <span v-for="t in r.tags" :key="t" class="badge badge-blue" style="margin-left: 6px">{{ t }}</span>
          </span>
          <span v-if="r.status !== 'ok'" class="badge badge-danger">{{ r.status === 'missing' ? 'Falta el archivo' : 'No se reproduce' }}</span>
        </label>
        <p v-if="!resources.length" class="empty">{{ tag ? `No hay materiales en el tema «${tag}».` : 'No hay materiales. Use «Agregar archivos nuevos» o «Agregar enlace».' }}</p>
      </template>
      <template v-if="tab === 'question'">
        <label v-for="q in questions" :key="q.id" class="list-item clickable check" :data-testid="`pick-question`">
          <input type="checkbox" :checked="selected.includes(q.id)" @change="toggle(q.id)" />
          <FileText :size="20" />
          <span class="spacer">
            <strong>{{ q.text }}</strong>
            <span v-if="q.category" class="subtle"> · {{ q.category }}</span>
          </span>
        </label>
        <p v-if="!questions.length" class="empty">No hay preguntas aprobadas. Puede crearlas o pegarlas aquí mismo.</p>
      </template>
      <template v-if="tab === 'article'">
        <section v-for="t in topics" :key="topicKey(t)" class="pick-topic-block">
          <div v-if="t.category || topics.length > 1" class="pick-topic" data-testid="pick-topic">
            <button class="pick-topic-fold" :aria-expanded="topicOpen(t)" :disabled="!foldable" @click="toggleTopic(t)">
              <component :is="topicOpen(t) ? ChevronDown : ChevronRight" v-if="foldable" :size="18" />
              <span class="spacer">
                <strong>{{ t.category || 'Sin tema' }}</strong>
                <span class="subtle"> · {{ topicInfo(t) }}</span>
              </span>
            </button>
            <!-- Al buscar se ven solo las entradas encontradas: ahí no se ofrece «todo el tema». -->
            <button
              v-if="!search.trim()"
              class="btn btn-sm"
              :class="{ 'btn-primary': !topicAllSelected(t) }"
              data-testid="pick-topic-all"
              @click="toggleTopicAll(t)"
            >
              {{ topicAllSelected(t) ? 'Quitar el tema' : 'Usar todo el tema' }}
            </button>
          </div>
          <label v-for="a in topicOpen(t) ? t.items : []" :key="a.id" class="list-item clickable check pick-article" data-testid="pick-article">
            <input type="checkbox" :checked="selected.includes(a.id)" @change="toggle(a.id)" />
            <span class="spacer pick-article-text">
              <strong>{{ articleName(a) }}</strong>
              <span v-if="showSource" class="subtle"> · {{ a.sourceName }}</span>
              <span v-if="hits.get(a.id)" class="pick-excerpt" data-testid="pick-article-hit">
                {{ hits.get(a.id)!.before }}<mark>{{ hits.get(a.id)!.match }}</mark>{{ hits.get(a.id)!.after }}
              </span>
              <span v-else class="pick-excerpt">{{ excerpt(a.text) }}</span>
            </span>
            <span v-if="a.page" class="badge" data-testid="pick-article-page" :title="`Empieza en la página ${a.page} del PDF de «${a.sourceName}»`">pág. {{ a.page }}</span>
            <span v-if="a.validationStatus === 'pending'" class="badge badge-warn">{{ validationStatuses.pending }}</span>
          </label>
        </section>
        <p v-if="!articles.length" class="empty">
          {{ search.trim() ? `No se encontró «${search.trim()}». Pruebe con otra palabra.` : 'No hay artículos ni secciones. Cárguelos en «Normativa».' }}
        </p>
      </template>
    </div>
    <template #footer>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button class="btn btn-primary btn-lg" :disabled="!count" data-testid="picker-add" @click="emit('add', tab, selected)">
        Agregar {{ count || '' }}
      </button>
    </template>
    <QuestionEditor v-if="creating" @close="creating = false" @saved="(q) => onCreated([q.id])" />
    <LinkDialog v-if="addingLink" @close="addingLink = false" @saved="onLinkSaved" />
    <PasteQuestionsDialog v-if="pasting" @close="pasting = false" @created="(qs) => onCreated(qs.map((q) => q.id))" />
  </Modal>
</template>

<style scoped>
.pick-topic {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 6px;
  background: var(--surface-2);
  border-radius: 8px;
  margin-top: 6px;
}
.pick-topic-fold {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  background: none;
  border: 0;
  padding: 4px;
  font: inherit;
  color: inherit;
  text-align: left;
  cursor: pointer;
}
.pick-topic-fold:disabled {
  cursor: default;
}
.pick-article {
  align-items: flex-start;
  padding-left: 14px;
}
.pick-article input {
  flex: none;
  margin-top: 3px;
}
.pick-article-text {
  min-width: 0;
}
.pick-excerpt {
  display: block;
  color: var(--muted);
  font-size: 14px;
  margin-top: 2px;
}
.pick-excerpt mark {
  background: var(--warn-bg);
  color: inherit;
  border-radius: 3px;
  padding: 0 2px;
}
.pick-source {
  max-width: 320px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
