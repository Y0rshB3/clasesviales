<script setup lang="ts">
// Elegir materiales, preguntas o artículos para agregar a una parte de la clase.
import { computed, onMounted, ref, watch } from 'vue'
import { ClipboardPaste, FileText, Image, Link, Plus, Presentation, Upload, Video } from 'lucide-vue-next'
import type { ItemType, LegalArticle, Question, Resource, TagCount } from '@shared/types'
import { formatDuration } from '@shared/format'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { resourceKinds, validationStatuses } from '@/texts/es'
import Modal from './Modal.vue'
import { articleName } from '@shared/lawFormat'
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
  if (tab.value === 'article') articles.value = (await ui.attempt(() => api.legal.articles({ search: s }))) ?? []
}
onMounted(load)
watch(tab, () => {
  selected.value = []
  load()
})
watch(tag, load)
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

const icon = (r: Resource) => ({ pdf: Presentation, video: Video, image: Image, link: Link, slides: Presentation })[r.kind]
const count = computed(() => selected.value.length)
</script>

<template>
  <Modal :title="`Agregar a «${blockTitle}»`" wide @close="emit('close')">
    <div class="chips" role="tablist">
      <button class="chip" role="tab" :aria-pressed="tab === 'resource'" @click="tab = 'resource'">Materiales</button>
      <button class="chip" role="tab" :aria-pressed="tab === 'question'" data-testid="tab-questions" @click="tab = 'question'">Preguntas</button>
      <button class="chip" role="tab" :aria-pressed="tab === 'article'" @click="tab = 'article'">Artículos de normativa</button>
    </div>
    <div class="row">
      <input v-model="search" class="input spacer" placeholder="Buscar…" aria-label="Buscar" />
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
        <label v-for="a in articles" :key="a.id" class="list-item clickable check">
          <input type="checkbox" :checked="selected.includes(a.id)" @change="toggle(a.id)" />
          <span class="spacer">
            <strong>{{ articleName(a) }}</strong>
            <span class="subtle"> · {{ a.sourceName }}</span>
          </span>
          <span v-if="a.validationStatus === 'pending'" class="badge badge-warn">{{ validationStatuses.pending }}</span>
        </label>
        <p v-if="!articles.length" class="empty">No hay artículos. Cárguelos en «Normativa».</p>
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
