<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Cloud, Copy, Download, Laptop, Sparkles, TriangleAlert } from 'lucide-vue-next'
import type { AiRequest, AiResult, AiStatus, AudienceView, DraftQuestion, LegalArticle, Resource, Slide } from '@shared/types'
import AudienceStage from '@shared/components/AudienceStage.vue'
import { toPublic } from '@shared/slides'
import { optionLabel } from '@shared/format'
import { formatMinutes } from '@shared/time'
import { extractText } from '@shared/pdf'
import { platform } from '@shared/platform'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { blockKinds, fileFilters } from '@/texts/es'
import Modal from '@/components/Modal.vue'

type Action = 'questions' | 'slides' | 'class_plan' | 'explain_article' | 'improve_text' | 'examples' | 'objectives'
const actions: { id: Action; label: string }[] = [
  { id: 'questions', label: 'Generar preguntas' },
  { id: 'slides', label: 'Diapositivas' },
  { id: 'class_plan', label: 'Plan de clase' },
  { id: 'explain_article', label: 'Explicar un artículo' },
  { id: 'improve_text', label: 'Mejorar una presentación' },
  { id: 'examples', label: 'Ejemplos prácticos' },
  { id: 'objectives', label: 'Objetivos de aprendizaje' },
]

const router = useRouter()
const ui = useUi()
const status = ref<AiStatus | null>(null)
const action = ref<Action>('questions')
const topic = ref('')
const count = ref(5)
const difficulty = ref('media')
const optionCount = ref(4)
const minutes = ref(90)
const articleIds = ref<string[]>([])
const text = ref('')
const articles = ref<LegalArticle[]>([])
const pdfs = ref<Resource[]>([])
const pdfId = ref('')
const pageFrom = ref(1)
const pageTo = ref(5)
const running = ref<string | null>(null)
const result = ref<AiResult | null>(null)
const drafts = ref<(DraftQuestion & { keep: boolean })[]>([])
const confirmRemote = ref(false)

onMounted(async () => {
  status.value = (await ui.attempt(() => api.ai.status())) ?? null
  articles.value = (await ui.attempt(() => api.legal.articles())) ?? []
  pdfs.value = (await ui.attempt(() => api.resources.list({ kind: 'pdf' }))) ?? []
  pdfId.value = pdfs.value[0]?.id ?? ''
})

const sendSummary = computed(() => {
  const parts: string[] = []
  if (topic.value && action.value !== 'explain_article' && action.value !== 'improve_text') parts.push(`el tema «${topic.value}»`)
  if (articleIds.value.length && ['questions', 'explain_article', 'examples'].includes(action.value)) parts.push(`${articleIds.value.length} artículo(s) de su normativa`)
  if (text.value && ['questions', 'improve_text'].includes(action.value)) parts.push(`${text.value.length} caracteres de texto`)
  return parts.join(', ') || 'su pedido'
})

async function loadPdfText() {
  if (!pdfId.value) return
  const t = await ui.attempt(() => extractText(pdfId.value, pageFrom.value, pageTo.value))
  if (t != null) text.value = t || 'No se encontró texto (puede ser una presentación con imágenes).'
}

function request(): AiRequest {
  return {
    action: action.value,
    topic: topic.value,
    count: count.value,
    difficulty: difficulty.value,
    optionCount: optionCount.value,
    minutes: minutes.value,
    articleIds: ['questions', 'explain_article', 'examples'].includes(action.value) ? articleIds.value : [],
    text: ['questions', 'improve_text'].includes(action.value) ? text.value : '',
    jobId: crypto.randomUUID(),
  }
}

function ask() {
  if (status.value?.remote) confirmRemote.value = true
  else run()
}

async function run() {
  confirmRemote.value = false
  const req = request()
  running.value = req.jobId
  result.value = null
  const r = await ui.attempt(() => api.ai.run(req))
  running.value = null
  if (!r) return
  result.value = r
  drafts.value = r.questions.map((q) => ({ ...q, keep: true }))
  for (const w of r.warnings) ui.toast(w, 'info')
}

async function cancel() {
  if (running.value) await api.ai.cancel(running.value)
}

async function saveDrafts() {
  const keep = drafts.value.filter((d) => d.keep).map(({ keep: _keep, ...d }) => d)
  const saved = await ui.attempt(() => api.ai.saveDrafts(keep, topic.value))
  if (saved) {
    ui.toast(`${saved.length} preguntas guardadas como BORRADOR. Revíselas y apruébelas en «Preguntas».`, 'ok', {
      label: 'Revisar ahora',
      run: () => void router.push('/preguntas?estado=draft'),
    })
    drafts.value = []
  }
}

async function createClassFromPlan() {
  const r = result.value
  if (!r?.plan.length) return
  const total = r.plan.reduce((a, b) => a + b.minutes, 0)
  const created = await ui.attempt(() => api.classes.create({ moduleId: null, title: topic.value || 'Clase propuesta', targetMinutes: total, templateId: 'builtin:empty' }))
  if (!created) return
  const first = created.blocks[0]
  for (const b of r.plan) {
    await api.blocks.add({ classId: created.id, title: b.title, kind: b.kind, plannedMinutes: b.minutes, position: null }).then(async (d) => {
      const nb = d.blocks[d.blocks.length - 1]
      if (b.ideas) await api.blocks.update(nb.id, { notes: `Ideas del asistente (revisar): ${b.ideas}` })
    })
  }
  await api.blocks.remove(first.id)
  router.push(`/clases/${created.id}`)
}

function slidePreview(s: Slide, i: number, total: number): AudienceView {
  return { revision: 1, stage: { type: 'slide', index: i + 1, total, slide: toPublic(s, 'blue') } }
}

async function createDeckFromDraft() {
  const r = result.value
  if (!r?.slides.length) return
  const created = await ui.attempt(() => api.slides.createFromDraft(topic.value || 'Presentación propuesta', { theme: 'blue', slides: r.slides }))
  if (created) {
    ui.toast('Presentación creada como borrador: revísela y corríjala antes de usarla.', 'ok')
    router.push(`/diapositivas/${created.id}`)
  }
}

const textOut = computed(() => [result.value?.text, ...(result.value?.items ?? []).map((i) => `• ${i}`)].filter(Boolean).join('\n'))

async function copyOut() {
  await navigator.clipboard.writeText(textOut.value)
  ui.toast('Copiado.', 'ok')
}
async function exportOut() {
  const path = await platform.pickSavePath('sugerencias.txt', fileFilters.text)
  if (path && (await ui.attempt(() => api.files.writeText(path, textOut.value)))) ui.toast('Resumen guardado.', 'ok')
}
</script>

<template>
  <div class="page" data-testid="assistant">
    <div class="page-head">
      <div>
        <h1>Asistente IA</h1>
        <p class="page-sub">Ayuda a preparar contenido. Todo lo que propone es un borrador que usted revisa: no es una fuente legal.</p>
      </div>
      <span class="spacer" />
      <span v-if="status" class="badge" :class="status.remote ? 'badge-warn' : 'badge-ok'" style="font-size: 14px; padding: 6px 12px">
        <component :is="status.remote ? Cloud : Laptop" :size="16" />
        {{ status.remote ? 'En línea (Gemini)' : 'Local (Ollama)' }} · {{ status.model || 'sin modelo' }}
      </span>
    </div>

    <div v-if="status && !status.available" class="notice notice-warn">
      <TriangleAlert :size="20" class="icon" />
      <span class="spacer">{{ status.message }}</span>
      <RouterLink to="/ajustes#ia" class="btn btn-sm">Ajustes</RouterLink>
    </div>

    <div class="chips">
      <button v-for="a in actions" :key="a.id" class="chip" :aria-pressed="action === a.id" @click="action = a.id; result = null">{{ a.label }}</button>
    </div>

    <section class="card col">
      <label v-if="action !== 'explain_article' && action !== 'improve_text'" class="field">
        <span>Tema</span>
        <input v-model="topic" class="input" placeholder="Ej.: Prioridad de paso en intersecciones" data-testid="ai-topic" />
      </label>
      <p v-if="action === 'slides'" class="hint">La IA propone textos y diseños; usted los revisa y agrega las imágenes en el editor.</p>
      <div v-if="action === 'questions'" class="grid grid-3">
        <div class="field"><span>Cantidad</span>
          <div class="chips"><button v-for="n in [3, 5, 10]" :key="n" class="chip" :aria-pressed="count === n" @click="count = n">{{ n }}</button></div>
        </div>
        <label class="field"><span>Dificultad</span>
          <select v-model="difficulty" class="select"><option value="fácil">Fácil</option><option value="media">Media</option><option value="difícil">Difícil</option></select>
        </label>
        <div class="field"><span>Opciones por pregunta</span>
          <div class="chips"><button v-for="n in [3, 4]" :key="n" class="chip" :aria-pressed="optionCount === n" @click="optionCount = n">{{ n }}</button></div>
        </div>
      </div>
      <div v-if="action === 'slides'" class="field"><span>Cantidad de diapositivas</span>
        <div class="chips"><button v-for="n in [5, 8, 12]" :key="n" class="chip" :aria-pressed="count === n" @click="count = n">{{ n }}</button></div>
      </div>
      <div v-if="action === 'class_plan'" class="field"><span>Duración</span>
        <div class="chips"><button v-for="m in [60, 75, 90]" :key="m" class="chip" :aria-pressed="minutes === m" @click="minutes = m">{{ formatMinutes(m) }}</button></div>
      </div>
      <div v-if="['questions', 'explain_article', 'examples'].includes(action)" class="field">
        <span>{{ action === 'explain_article' ? 'Artículo' : 'Artículos de referencia (opcional)' }}</span>
        <div v-if="articles.length" class="chips">
          <button
            v-for="a in articles"
            :key="a.id"
            class="chip"
            :aria-pressed="articleIds.includes(a.id)"
            @click="action === 'explain_article' ? (articleIds = [a.id]) : (articleIds = articleIds.includes(a.id) ? articleIds.filter((x) => x !== a.id) : [...articleIds, a.id])"
          >
            {{ a.number ? `Art. ${a.number}` : a.title }} · {{ a.sourceName }}
          </button>
        </div>
        <p v-else class="hint">No hay artículos cargados. Sin artículos, la IA no citará ninguna norma.</p>
      </div>
      <template v-if="action === 'improve_text'">
        <div class="row">
          <select v-model="pdfId" class="select" style="width: auto" aria-label="Presentación">
            <option v-for="p in pdfs" :key="p.id" :value="p.id">{{ p.title }}</option>
          </select>
          páginas <input v-model.number="pageFrom" type="number" min="1" class="input" style="width: 80px" /> a
          <input v-model.number="pageTo" type="number" min="1" class="input" style="width: 80px" />
          <button class="btn" :disabled="!pdfId" @click="loadPdfText">Extraer texto</button>
        </div>
      </template>
      <label v-if="action === 'improve_text' || action === 'questions'" class="field">
        <span>{{ action === 'improve_text' ? 'Texto que se enviará (puede editarlo)' : 'Material de apoyo (opcional)' }}</span>
        <textarea v-model="text" class="textarea" rows="5" />
      </label>
      <div class="row">
        <button class="btn btn-primary btn-lg" :disabled="!!running || !status?.available" data-testid="ai-run" @click="ask"><Sparkles :size="20" /> {{ running ? 'Generando…' : 'Generar' }}</button>
        <button v-if="running" class="btn" @click="cancel">Cancelar</button>
        <span v-if="running" class="subtle">La IA local puede tardar un poco según el equipo.</span>
      </div>
    </section>

    <!-- Resultados -->
    <section v-if="drafts.length" class="card col" data-testid="ai-drafts">
      <div class="row">
        <h2 class="spacer">Borradores ({{ drafts.length }})</h2>
        <span class="badge badge-warn">Revisión obligatoria</span>
      </div>
      <p class="small muted">Corrija lo que haga falta. Se guardarán como borrador y deberá aprobarlas antes de usarlas en clase.</p>
      <div v-for="(d, i) in drafts" :key="i" class="card col" style="box-shadow: none; gap: 6px">
        <label class="check"><input v-model="d.keep" type="checkbox" /> <strong>Pregunta {{ i + 1 }}</strong></label>
        <textarea v-model="d.question" class="textarea" rows="2" />
        <div v-for="(_, oi) in d.options" :key="oi" class="row">
          <input type="radio" :name="`d${i}`" :checked="d.correctOptionIndex === oi" @change="d.correctOptionIndex = oi" />
          <span class="badge">{{ optionLabel(oi) }}</span>
          <input v-model="d.options[oi]" class="input spacer" />
        </div>
        <textarea v-model="d.explanation" class="textarea" rows="2" placeholder="Explicación" />
        <p v-if="!d.articleIds.length" class="hint" style="color: var(--warn)">Sin referencia normativa verificada: revísela con la fuente oficial.</p>
      </div>
      <button class="btn btn-primary btn-lg" style="justify-self: start" data-testid="ai-save" @click="saveDrafts">Guardar como borrador</button>
    </section>

    <section v-if="result?.slides.length" class="card col" data-testid="ai-slides">
      <div class="row">
        <h2 class="spacer">Diapositivas propuestas ({{ result.slides.length }})</h2>
        <span class="badge badge-warn">Borrador para revisar</span>
      </div>
      <div class="grid" style="grid-template-columns: repeat(auto-fill, minmax(220px, 1fr))">
        <div v-for="(s, i) in result.slides" :key="s.id" style="aspect-ratio: 16/9; border-radius: 8px; overflow: hidden; box-shadow: var(--shadow)">
          <AudienceStage :view="slidePreview(s, i, result.slides.length)" />
        </div>
      </div>
      <button class="btn btn-primary btn-lg" style="justify-self: start" data-testid="ai-create-deck" @click="createDeckFromDraft">
        Crear la presentación y editarla
      </button>
    </section>

    <section v-if="result?.plan.length" class="card col">
      <h2>Plan propuesto</h2>
      <table class="table">
        <thead><tr><th>Parte</th><th>Tipo</th><th>Min</th><th>Ideas</th></tr></thead>
        <tbody>
          <tr v-for="(b, i) in result.plan" :key="i"><td>{{ b.title }}</td><td>{{ blockKinds[b.kind] }}</td><td>{{ b.minutes }}</td><td class="small">{{ b.ideas }}</td></tr>
        </tbody>
      </table>
      <button class="btn btn-primary" style="justify-self: start" @click="createClassFromPlan">Crear una clase con este plan</button>
    </section>

    <section v-if="result && (result.text || result.items.length)" class="card col">
      <h2>Resultado</h2>
      <p v-if="result.text" style="white-space: pre-wrap">{{ result.text }}</p>
      <ul v-if="result.items.length"><li v-for="(it, i) in result.items" :key="i">{{ it }}</li></ul>
      <div class="row">
        <button class="btn" @click="copyOut"><Copy :size="18" /> Copiar</button>
        <button class="btn" @click="exportOut"><Download :size="18" /> Exportar resumen</button>
      </div>
    </section>

    <Modal v-if="confirmRemote" title="Enviar a la IA en línea" @close="confirmRemote = false">
      <p>Se enviará a Google (Gemini): <strong>{{ sendSummary }}</strong>.</p>
      <p class="small muted">No incluya datos personales de alumnos. Si prefiere que nada salga del equipo, use la IA local (Ollama).</p>
      <template #footer>
        <button class="btn" @click="confirmRemote = false">Cancelar</button>
        <button class="btn btn-primary" @click="run">Enviar</button>
      </template>
    </Modal>
  </div>
</template>
