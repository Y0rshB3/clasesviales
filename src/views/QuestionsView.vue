<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { CircleCheck, ClipboardPaste, Download, FileSpreadsheet, ListChecks, Pencil, Plus, Scale, Sparkles, Trash2 } from 'lucide-vue-next'
import type { Question, QuestionStatus } from '@shared/types'
import { optionLabel } from '@shared/format'
import { platform } from '@shared/platform'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { questionKinds, questionStatuses, fileFilters } from '@/texts/es'
import { CSV_TEMPLATE, parseQuestionsCsv, type ParsedQuestion } from '@/lib/questionParser'
import QuestionEditor from '@/components/QuestionEditor.vue'
import PasteQuestionsDialog from '@/components/PasteQuestionsDialog.vue'

const route = useRoute()
const ui = useUi()
const items = ref<Question[]>([])
const status = ref<QuestionStatus | null>((route.query.estado as QuestionStatus) ?? null)
const category = ref('')
const categories = ref<string[]>([])
const search = ref('')
const editing = ref<Question | null | undefined>(undefined)
const pasting = ref(false)
const csvParsed = ref<ParsedQuestion[] | null>(null)

async function load() {
  items.value = (await ui.attempt(() => api.questions.list({ status: status.value, category: category.value || null, search: search.value || null }))) ?? []
  categories.value = (await ui.attempt(() => api.questions.categories())) ?? []
}
onMounted(load)
watch([status, category], load)
let t: number | undefined
watch(search, () => {
  window.clearTimeout(t)
  t = window.setTimeout(load, 200)
})

const drafts = computed(() => items.value.filter((q) => q.status === 'draft'))

async function setStatus(q: Question, s: QuestionStatus) {
  await ui.attempt(() => api.questions.setStatus([q.id], s))
  await load()
}

async function approveAll() {
  await ui.attempt(() => api.questions.setStatus(drafts.value.map((q) => q.id), 'approved'))
  await load()
}

async function remove(q: Question) {
  if ((await ui.attempt(() => api.questions.remove(q.id))) === undefined) return
  await load()
  ui.toast('Pregunta enviada a la papelera.', 'info', { label: 'Deshacer', run: async () => { await api.trash.restore('questions', q.id); await load() } })
}

async function importCsv() {
  const path = await platform.pickOpenPath(fileFilters.csv)
  if (!path) return
  const text = await ui.attempt(() => api.files.readText(path))
  if (text != null) csvParsed.value = parseQuestionsCsv(text).map((q) => ({ ...q, input: q.input ? { ...q.input, origin: 'csv' } : null }))
}

async function downloadTemplate() {
  const path = await platform.pickSavePath('plantilla-preguntas.csv', fileFilters.csv)
  if (!path) return
  if (await ui.attempt(() => api.files.writeText(path, CSV_TEMPLATE))) ui.toast('Plantilla guardada. Ábrala con Excel, complétela y guárdela como CSV.', 'ok')
}
</script>

<template>
  <div class="page" data-testid="questions">
    <div class="page-head">
      <div>
        <h1>Preguntas</h1>
        <p class="page-sub">Su banco de preguntas. Solo las aprobadas aparecen al armar clases.</p>
      </div>
      <span class="spacer" />
      <button class="btn btn-lg" @click="downloadTemplate"><Download :size="20" /> Plantilla Excel</button>
      <button class="btn btn-lg" @click="importCsv"><FileSpreadsheet :size="20" /> Importar Excel</button>
      <button class="btn btn-lg" data-testid="paste-questions" @click="pasting = true"><ClipboardPaste :size="20" /> Pegar desde Word</button>
      <button class="btn btn-primary btn-lg" data-testid="new-question" @click="editing = null"><Plus :size="20" /> Nueva pregunta</button>
    </div>

    <div class="row">
      <div class="chips">
        <button class="chip" :aria-pressed="status === null" @click="status = null">Todas</button>
        <button v-for="(label, s) in questionStatuses" :key="s" class="chip" :aria-pressed="status === s" @click="status = s">{{ label }}</button>
      </div>
      <select v-model="category" class="select" style="width: auto" aria-label="Categoría">
        <option value="">Todas las categorías</option>
        <option v-for="c in categories" :key="c" :value="c">{{ c }}</option>
      </select>
      <span class="spacer" />
      <input v-model="search" class="input" style="max-width: 320px" placeholder="Buscar en preguntas y opciones…" aria-label="Buscar preguntas" />
    </div>

    <div v-if="drafts.length" class="notice">
      <Sparkles :size="20" class="icon" />
      <span class="spacer">{{ drafts.length }} preguntas en borrador. Revíselas antes de usarlas en clase.</span>
      <button class="btn btn-sm" @click="approveAll">Aprobar todas</button>
    </div>

    <div v-if="!items.length" class="card empty">
      <ListChecks :size="40" />
      <h3>No hay preguntas{{ status ? ' con este filtro' : '' }}</h3>
      <p>La forma más rápida: copie sus preguntas desde Word y use «Pegar desde Word».</p>
    </div>

    <div class="col">
      <div v-for="q in items" :key="q.id" class="card" style="padding: 14px 16px" :data-testid="`question-card`">
        <div class="row" style="align-items: flex-start">
          <div class="spacer col" style="gap: 6px">
            <strong style="font-size: 16.5px">{{ q.text }}</strong>
            <div class="row" style="gap: 14px">
              <span
                v-for="(o, i) in q.options"
                :key="o.id"
                class="small"
                :style="{ color: o.isCorrect ? 'var(--ok)' : 'var(--muted)', fontWeight: o.isCorrect ? 700 : 400 }"
                >{{ optionLabel(i) }}) {{ o.text }} <CircleCheck v-if="o.isCorrect" :size="14"
              /></span>
            </div>
            <div class="row" style="gap: 6px">
              <span class="badge" :class="{ 'badge-ok': q.status === 'approved', 'badge-warn': q.status === 'draft' }">{{ questionStatuses[q.status] }}</span>
              <span class="badge">{{ questionKinds[q.kind] }}</span>
              <span v-if="q.category" class="badge badge-blue">{{ q.category }}</span>
              <span v-if="q.origin === 'ai'" class="badge badge-warn"><Sparkles :size="12" /> Generada por IA · Revisar</span>
              <span v-if="q.articleIds.length" class="badge"><Scale :size="12" /> {{ q.articleIds.length }} artículo(s)</span>
            </div>
          </div>
          <button v-if="q.status === 'draft'" class="btn btn-sm btn-primary" @click="setStatus(q, 'approved')">Aprobar</button>
          <button v-if="q.status === 'approved'" class="btn btn-sm" @click="setStatus(q, 'inactive')">Desactivar</button>
          <button v-if="q.status === 'inactive'" class="btn btn-sm" @click="setStatus(q, 'approved')">Activar</button>
          <button class="btn btn-ghost btn-icon btn-sm" aria-label="Editar" @click="editing = q"><Pencil :size="16" /></button>
          <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar" @click="remove(q)"><Trash2 :size="16" /></button>
        </div>
      </div>
    </div>

    <QuestionEditor v-if="editing !== undefined" :question="editing" @close="editing = undefined" @saved="editing = undefined; load()" />
    <PasteQuestionsDialog v-if="pasting" @close="pasting = false" @created="pasting = false; load()" />
    <PasteQuestionsDialog v-if="csvParsed" :initial="csvParsed" title="Importar desde Excel" @close="csvParsed = null" @created="csvParsed = null; load()" />
  </div>
</template>
