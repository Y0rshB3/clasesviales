<script setup lang="ts">
// Asistente IA guiado: primero pregunta «¿Qué quiere hacer?» y después lleva al
// profesor paso a paso. Todo lo que propone la IA es un borrador que él revisa.
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  ArrowLeft,
  CircleCheck,
  Cloud,
  Copy,
  Download,
  GraduationCap,
  Laptop,
  Lightbulb,
  ListChecks,
  MessageSquareText,
  Presentation,
  Scale,
  SkipForward,
  Sparkles,
  TriangleAlert,
  WandSparkles,
} from 'lucide-vue-next'
import type { AiRequest, AiResult, AiStatus, AudienceView, ClassDetail, ClassSummary, DraftQuestion, LegalArticle, Module, Resource, Slide } from '@shared/types'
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
import { articleName } from '@shared/lawFormat'
import DurationPicker from '@/components/DurationPicker.vue'

type Goal = 'full_class' | 'slides' | 'questions' | 'law' | 'improve' | 'explain' | 'ideas'
const goals: { id: Goal; icon: unknown; title: string; desc: string; needsAi: boolean }[] = [
  { id: 'full_class', icon: GraduationCap, title: 'Armar una clase completa', desc: 'Paso a paso: las partes con sus minutos, las diapositivas y las preguntas. Usted revisa cada paso.', needsAi: true },
  { id: 'slides', icon: Presentation, title: 'Hacer diapositivas', desc: 'Para una de sus clases, para la próxima o sobre un tema.', needsAi: true },
  { id: 'questions', icon: ListChecks, title: 'Preparar preguntas para el celular', desc: 'Sobre un tema, para una clase o a partir de sus artículos.', needsAi: true },
  { id: 'law', icon: Scale, title: 'Buscar y guardar artículos o leyes', desc: 'Desde la página o el PDF oficial. La IA no los inventa; después puede resumirlos.', needsAi: false },
  { id: 'improve', icon: WandSparkles, title: 'Mejorar una presentación', desc: 'Sugerencias para un PDF, un PowerPoint o sus diapositivas.', needsAi: true },
  { id: 'explain', icon: MessageSquareText, title: 'Explicar un artículo con ejemplos', desc: 'En palabras sencillas, para los alumnos.', needsAi: true },
  { id: 'ideas', icon: Lightbulb, title: 'Ideas para la clase', desc: 'Ejemplos prácticos u objetivos de aprendizaje.', needsAi: true },
]
const STEPS = ['El plan de la clase', 'Las diapositivas', 'Las preguntas']

const route = useRoute()
const router = useRouter()
const ui = useUi()
const status = ref<AiStatus | null>(null)
const goal = ref<Goal | null>(null)
/** Clase completa: 1 plan, 2 diapositivas, 3 preguntas, 4 lista. */
const step = ref(1)
const topic = ref('')
const count = ref(5)
const difficulty = ref('media')
const optionCount = ref(4)
const minutes = ref(90)
const moduleId = ref<string | null>(null)
const ideaKind = ref<'examples' | 'objectives'>('examples')
const articleIds = ref<string[]>([])
const text = ref('')
const lawQuery = ref('')
const articles = ref<LegalArticle[]>([])
/** Con un manual cargado hay cientos de secciones: se muestran unas pocas y se busca por nombre. */
const ARTICLE_CHIPS = 18
const articleFilter = ref('')
const plain = (t: string) => t.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
const matchingArticles = computed(() => {
  const q = plain(articleFilter.value.trim())
  return q ? articles.value.filter((a) => plain(`${articleName(a)} ${a.sourceName}`).includes(q)) : articles.value
})
/** Primero los elegidos (siempre a la vista) y luego los primeros que coinciden. */
const shownArticles = computed(() => {
  const chosen = articles.value.filter((a) => articleIds.value.includes(a.id))
  const rest = matchingArticles.value.filter((a) => !articleIds.value.includes(a.id))
  return { list: [...chosen, ...rest.slice(0, ARTICLE_CHIPS)], hidden: Math.max(0, rest.length - ARTICLE_CHIPS) }
})
const presentations = ref<Resource[]>([])
const presId = ref('')
const pageFrom = ref(1)
const pageTo = ref(5)
const modules = ref<Module[]>([])
const classes = ref<ClassSummary[]>([])
const nextClass = ref<ClassSummary | null>(null)
/** ¿Para qué es? La próxima clase, otra clase o solo un tema. */
const forWhat = ref<'next' | 'class' | 'topic'>('topic')
const classId = ref<string | null>(null)
const classDetail = ref<ClassDetail | null>(null)
const blockId = ref('')
const running = ref<string | null>(null)
const result = ref<AiResult | null>(null)
const drafts = ref<(DraftQuestion & { keep: boolean })[]>([])
const confirmRemote = ref(false)
const done = ref({ deck: '', deckBlock: '', questions: 0, questionsBlock: '' })

onMounted(async () => {
  status.value = (await ui.attempt(() => api.ai.status())) ?? null
  articles.value = (await ui.attempt(() => api.legal.articles())) ?? []
  const res = (await ui.attempt(() => api.resources.list({}))) ?? []
  presentations.value = res.filter((r) => r.kind === 'pdf' || r.kind === 'slides')
  presId.value = presentations.value[0]?.id ?? ''
  modules.value = (await ui.attempt(() => api.modules.list())) ?? []
  classes.value = ((await ui.attempt(() => api.classes.list({}))) ?? []).filter((c) => !c.isTemplate)
  nextClass.value = (await ui.attempt(() => api.home()))?.nextClass ?? null
  const q = route.query.que
  if (typeof q === 'string' && goals.some((g) => g.id === q)) choose(q as Goal)
})

function reset() {
  result.value = null
  drafts.value = []
  running.value = null
}

function choose(g: Goal) {
  reset()
  goal.value = g
  step.value = 1
  topic.value = ''
  text.value = ''
  articleIds.value = []
  forWhat.value = 'topic'
  classId.value = null
  classDetail.value = null
  count.value = g === 'slides' ? 8 : 5
  done.value = { deck: '', deckBlock: '', questions: 0, questionsBlock: '' }
  if (g === 'improve') void loadPresentationText()
}

function back() {
  reset()
  goal.value = null
}

const action = computed(() => {
  switch (goal.value) {
    case 'full_class':
      return step.value === 1 ? 'class_plan' : step.value === 2 ? 'slides' : 'questions'
    case 'slides':
      return 'slides'
    case 'questions':
      return 'questions'
    case 'improve':
      return 'improve_text'
    case 'explain':
      return 'explain_article'
    case 'ideas':
      return ideaKind.value
    default:
      return ''
  }
})

// ---------- ¿Para qué clase? ----------
watch(forWhat, (v) => {
  if (v === 'next') classId.value = nextClass.value?.id ?? null
  else if (v === 'topic') classId.value = null
  else if (v === 'class' && !classes.value.some((c) => c.id === classId.value)) classId.value = classes.value[0]?.id ?? null
})
watch(classId, async (id) => {
  if (!id) {
    classDetail.value = null
    blockId.value = ''
    return
  }
  classDetail.value = (await ui.attempt(() => api.classes.get(id))) ?? null
  if (classDetail.value && goal.value !== 'full_class') topic.value = classDetail.value.title
  pickBlock()
})
watch(action, pickBlock)

/** Parte de la clase donde se agrega: las diapositivas en el tema; las preguntas en «Preguntas con celular». */
function pickBlock() {
  const blocks = classDetail.value?.blocks ?? []
  const kind = action.value === 'questions' ? 'quiz' : 'content'
  const b = blocks.find((x) => x.kind === kind) ?? (kind === 'quiz' ? blocks[blocks.length - 1] : blocks[0])
  blockId.value = b?.id ?? ''
}
const blockTitle = computed(() => classDetail.value?.blocks.find((b) => b.id === blockId.value)?.title ?? '')

// ---------- Mejorar una presentación ----------
watch(presId, () => {
  if (goal.value === 'improve') void loadPresentationText()
})
const presentation = computed(() => presentations.value.find((p) => p.id === presId.value) ?? null)
async function loadPresentationText() {
  const p = presentation.value
  if (!p) return
  if (p.kind === 'slides') {
    const doc = await ui.attempt(() => api.slides.get(p.id))
    if (!doc) return
    text.value = doc.deck.slides
      .map((s, i) => [`[Diapositiva ${i + 1}] ${s.title}`, s.body, s.leftTitle, s.left, s.rightTitle, s.right].filter(Boolean).join('\n'))
      .join('\n\n')
  } else {
    const t = await ui.attempt(() => extractText(p.id, pageFrom.value, pageTo.value))
    if (t != null) text.value = t || 'No se encontró texto (puede ser una presentación con imágenes).'
  }
}

// ---------- Generar ----------
const usesArticles = computed(() => ['questions', 'explain_article', 'examples'].includes(action.value))
const usesText = computed(() => ['questions', 'improve_text'].includes(action.value))
const sendSummary = computed(() => {
  const parts: string[] = []
  if (topic.value && !['explain_article', 'improve_text'].includes(action.value)) parts.push(`el tema «${topic.value}»`)
  if (articleIds.value.length && usesArticles.value) parts.push(`${articleIds.value.length} artículo(s) de su normativa`)
  if (text.value && usesText.value) parts.push(`${text.value.length} caracteres de texto`)
  return parts.join(', ') || 'su pedido'
})
const waitMessage = computed(() =>
  status.value?.remote ? 'Consultando a Gemini en línea… suele tardar unos segundos.' : 'La IA de este equipo está trabajando: puede tardar un poco según el equipo.',
)

function request(): AiRequest {
  return {
    action: action.value,
    topic: topic.value,
    count: count.value,
    difficulty: difficulty.value,
    optionCount: optionCount.value,
    minutes: minutes.value,
    articleIds: usesArticles.value ? articleIds.value : [],
    text: usesText.value ? text.value : '',
    jobId: crypto.randomUUID(),
  }
}

function ask() {
  if (action.value !== 'improve_text' && action.value !== 'explain_article' && !topic.value.trim() && !articleIds.value.length) {
    return ui.toast('Escriba el tema (por ejemplo, «Prioridad de paso en intersecciones»).', 'error')
  }
  if (status.value?.remote) confirmRemote.value = true
  else run()
}

async function run() {
  confirmRemote.value = false
  const req = request()
  running.value = req.jobId
  result.value = null
  drafts.value = []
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

// ---------- Usar el resultado ----------
async function createClassFromPlan() {
  const r = result.value
  if (!r?.plan.length) return
  const total = r.plan.reduce((a, b) => a + b.minutes, 0)
  const created = await ui.attempt(() =>
    api.classes.create({ moduleId: moduleId.value, title: topic.value || 'Clase propuesta', targetMinutes: total, templateId: 'builtin:empty' }),
  )
  if (!created) return
  const first = created.blocks[0]
  for (const b of r.plan) {
    const d = await api.blocks.add({ classId: created.id, title: b.title, kind: b.kind, plannedMinutes: b.minutes, position: null })
    const nb = d.blocks[d.blocks.length - 1]
    if (b.ideas) await api.blocks.update(nb.id, { notes: `Ideas del asistente (revisar): ${b.ideas}` })
  }
  await api.blocks.remove(first.id)
  classes.value = ((await api.classes.list({})) ?? []).filter((c) => !c.isTemplate)
  // Sigue con las diapositivas de esta misma clase.
  reset()
  forWhat.value = 'class'
  classId.value = created.id
  step.value = 2
  count.value = 8
  ui.toast('Clase creada. Ahora, las diapositivas.', 'ok')
}

function slidePreview(s: Slide, i: number, total: number): AudienceView {
  return { revision: 1, stage: { type: 'slide', index: i + 1, total, slide: toPublic(s, 'blue') } }
}

async function createDeckFromDraft() {
  const r = result.value
  if (!r?.slides.length) return
  const created = await ui.attempt(() => api.slides.createFromDraft(topic.value || 'Presentación propuesta', { theme: 'blue', slides: r.slides }))
  if (!created) return
  if (classId.value && blockId.value) {
    await ui.attempt(() => api.items.add({ blockId: blockId.value, itemType: 'resource', refId: created.id, position: null }))
    done.value.deck = created.title
    done.value.deckBlock = blockTitle.value
  }
  if (goal.value === 'full_class') {
    reset()
    step.value = 3
    count.value = 5
    ui.toast(`Diapositivas agregadas a «${done.value.deckBlock}». Ahora, las preguntas.`, 'ok')
    return
  }
  ui.toast(
    classId.value ? `Presentación creada y agregada a «${blockTitle.value}». Revísela y corríjala.` : 'Presentación creada como borrador: revísela y corríjala antes de usarla.',
    'ok',
  )
  router.push(`/diapositivas/${created.id}`)
}

async function saveDrafts() {
  const keep = drafts.value.filter((d) => d.keep).map(({ keep: _keep, ...d }) => d)
  if (!keep.length) return ui.toast('Marque al menos una pregunta.', 'error')
  const saved = await ui.attempt(() => api.ai.saveDrafts(keep, topic.value))
  if (!saved) return
  if (classId.value && blockId.value) {
    for (const q of saved) await ui.attempt(() => api.items.add({ blockId: blockId.value, itemType: 'question', refId: q.id, position: null }))
    done.value.questions = saved.length
    done.value.questionsBlock = blockTitle.value
  }
  drafts.value = []
  if (goal.value === 'full_class') {
    reset()
    step.value = 4
    return
  }
  ui.toast(
    classId.value
      ? `${saved.length} preguntas agregadas a «${blockTitle.value}» como BORRADOR. Revíselas en «Preguntas».`
      : `${saved.length} preguntas guardadas como BORRADOR. Revíselas y apruébelas en «Preguntas».`,
    'ok',
    { label: 'Revisar ahora', run: () => void router.push('/preguntas?estado=draft') },
  )
}

function skip() {
  reset()
  step.value += 1
}

function goLaw() {
  router.push({ path: '/normativa', query: { traer: lawQuery.value.trim() || '1' } })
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

const currentGoal = computed(() => goals.find((g) => g.id === goal.value) ?? null)
const canGenerate = computed(() => !!status.value?.available && !running.value)
</script>

<template>
  <div class="page" data-testid="assistant">
    <div class="page-head">
      <div>
        <h1>Asistente IA</h1>
        <p class="page-sub">Le ayuda a preparar sus clases. Todo lo que propone es un borrador que usted revisa: no es una fuente legal.</p>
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
      <RouterLink to="/ajustes#ia" class="btn btn-sm">Configurar la IA gratis</RouterLink>
    </div>

    <!-- ¿Qué quiere hacer? -->
    <template v-if="!goal">
      <h2>¿Qué quiere hacer?</h2>
      <div class="goals">
        <button v-for="g in goals" :key="g.id" class="card goal" :data-testid="`ai-goal-${g.id}`" @click="choose(g.id)">
          <component :is="g.icon" :size="28" color="var(--blue)" />
          <strong>{{ g.title }}</strong>
          <span class="small muted">{{ g.desc }}</span>
        </button>
      </div>
    </template>

    <template v-else>
      <div class="row">
        <button class="btn btn-ghost" data-testid="ai-back" @click="back"><ArrowLeft :size="18" /> Elegir otra cosa</button>
        <h2 class="spacer">{{ currentGoal?.title }}</h2>
      </div>

      <!-- Pasos de la clase completa -->
      <ol v-if="goal === 'full_class'" class="steps" data-testid="ai-steps">
        <li v-for="(s, i) in STEPS" :key="s" :class="{ current: step === i + 1, done: step > i + 1 }">
          <span class="step-n">{{ step > i + 1 ? '✓' : i + 1 }}</span> {{ s }}
        </li>
      </ol>

      <!-- Buscar y guardar artículos -->
      <section v-if="goal === 'law'" class="card col">
        <p>
          Los artículos y las leyes se traen desde la <strong>fuente oficial</strong> (la página o el PDF del gobierno). La IA no los busca por su cuenta
          porque podría inventarlos.
        </p>
        <label class="field">
          <span>¿Qué norma o qué artículos necesita?</span>
          <input v-model="lawQuery" class="input" placeholder="Ej.: ley de tránsito, reglamento de licencias de conducir" data-testid="ai-law-query" @keydown.enter="goLaw" />
        </label>
        <div class="row">
          <button class="btn btn-primary btn-lg" data-testid="ai-law-go" @click="goLaw"><Scale :size="20" /> Buscar y traer artículos</button>
        </div>
        <p class="hint">Se abre «Traer artículos» en Normativa. Después, cada artículo tiene el botón «Resumir» para tenerlo en palabras simples.</p>
      </section>

      <!-- Clase completa: lista -->
      <section v-else-if="goal === 'full_class' && step === 4" class="card col" data-testid="ai-full-done">
        <div class="row"><CircleCheck :size="28" color="var(--ok)" /><h2>¡Su clase está armada!</h2></div>
        <ul style="line-height: 1.9; margin: 0">
          <li><strong>{{ classDetail?.title }}</strong>: {{ classDetail?.blocks.length }} partes, {{ formatMinutes(classDetail?.targetMinutes ?? 0) }}.</li>
          <li v-if="done.deck">Diapositivas «{{ done.deck }}» en «{{ done.deckBlock }}».</li>
          <li v-if="done.questions">{{ done.questions }} preguntas en «{{ done.questionsBlock }}», como borrador: revíselas antes de usarlas.</li>
        </ul>
        <p class="small muted">Revise todo en el editor de la clase: puede cambiar los minutos, los textos y agregar sus PDF y videos.</p>
        <div class="row">
          <button class="btn btn-primary btn-lg" data-testid="ai-open-class" @click="router.push(`/clases/${classId}`)">Abrir la clase</button>
          <button v-if="done.questions" class="btn" @click="router.push('/preguntas?estado=draft')">Revisar las preguntas</button>
          <button class="btn btn-ghost" @click="back">Hacer otra cosa</button>
        </div>
      </section>

      <!-- Formulario -->
      <section v-else class="card col">
        <!-- ¿Para qué es? -->
        <div v-if="goal === 'slides' || goal === 'questions'" class="field">
          <span>¿Para qué es?</span>
          <div class="chips">
            <button v-if="nextClass" class="chip" :aria-pressed="forWhat === 'next'" data-testid="ai-for-next" @click="forWhat = 'next'">
              La próxima clase: {{ nextClass.title }}
            </button>
            <button v-if="classes.length" class="chip" :aria-pressed="forWhat === 'class'" data-testid="ai-for-class" @click="forWhat = 'class'">Otra de mis clases</button>
            <button class="chip" :aria-pressed="forWhat === 'topic'" data-testid="ai-for-topic" @click="forWhat = 'topic'">Solo un tema</button>
          </div>
          <select v-if="forWhat === 'class'" v-model="classId" class="select" data-testid="ai-class" aria-label="Clase">
            <option v-for="c in classes" :key="c.id" :value="c.id">{{ c.title }}{{ c.moduleName ? ` · ${c.moduleName}` : '' }}</option>
          </select>
        </div>
        <label v-if="classDetail && (goal === 'slides' || goal === 'questions' || (goal === 'full_class' && step > 1))" class="field">
          <span>{{ action === 'questions' ? '¿En qué parte de la clase van las preguntas?' : '¿En qué parte de la clase van las diapositivas?' }}</span>
          <select v-model="blockId" class="select" data-testid="ai-block">
            <option v-for="b in classDetail.blocks" :key="b.id" :value="b.id">{{ b.title }} · {{ formatMinutes(b.plannedMinutes) }}</option>
          </select>
        </label>

        <label v-if="!['explain_article', 'improve_text'].includes(action)" class="field">
          <span>{{ goal === 'full_class' && step === 1 ? '¿Sobre qué es la clase?' : 'Tema' }}</span>
          <input v-model="topic" class="input" placeholder="Ej.: Prioridad de paso en intersecciones" data-testid="ai-topic" />
        </label>

        <!-- Plan de la clase -->
        <div v-if="action === 'class_plan'" class="grid grid-2">
          <div class="field">
            <span>¿Cuánto dura?</span>
            <DurationPicker v-model="minutes" />
          </div>
          <label class="field">
            <span>Módulo (opcional)</span>
            <select v-model="moduleId" class="select">
              <option :value="null">Sin módulo</option>
              <option v-for="m in modules" :key="m.id" :value="m.id">{{ m.name }}</option>
            </select>
          </label>
        </div>

        <!-- Diapositivas -->
        <template v-if="action === 'slides'">
          <div class="field"><span>¿Cuántas diapositivas?</span>
            <div class="chips"><button v-for="n in [5, 8, 12]" :key="n" class="chip" :aria-pressed="count === n" @click="count = n">{{ n }}</button></div>
          </div>
          <p class="hint">La IA propone textos y diseños; usted los revisa y agrega las imágenes en el editor.</p>
        </template>

        <!-- Preguntas -->
        <div v-if="action === 'questions'" class="grid grid-3">
          <div class="field"><span>¿Cuántas preguntas?</span>
            <div class="chips"><button v-for="n in [3, 5, 10]" :key="n" class="chip" :aria-pressed="count === n" @click="count = n">{{ n }}</button></div>
          </div>
          <label class="field"><span>Dificultad</span>
            <select v-model="difficulty" class="select"><option value="fácil">Fácil</option><option value="media">Media</option><option value="difícil">Difícil</option></select>
          </label>
          <div class="field"><span>Opciones por pregunta</span>
            <div class="chips"><button v-for="n in [3, 4]" :key="n" class="chip" :aria-pressed="optionCount === n" @click="optionCount = n">{{ n }}</button></div>
          </div>
        </div>

        <!-- Ideas -->
        <div v-if="goal === 'ideas'" class="field"><span>¿Qué necesita?</span>
          <div class="chips">
            <button class="chip" :aria-pressed="ideaKind === 'examples'" @click="ideaKind = 'examples'">Ejemplos prácticos</button>
            <button class="chip" :aria-pressed="ideaKind === 'objectives'" @click="ideaKind = 'objectives'">Objetivos de aprendizaje</button>
          </div>
        </div>

        <!-- Artículos -->
        <div v-if="usesArticles" class="field">
          <span>{{ action === 'explain_article' ? '¿Qué artículo quiere explicar?' : 'Artículos de su normativa para basarse (opcional)' }}</span>
          <template v-if="articles.length">
            <input
              v-if="articles.length > ARTICLE_CHIPS"
              v-model="articleFilter"
              class="input"
              type="search"
              placeholder="Buscar por número o por tema (por ejemplo: señales)"
              aria-label="Buscar un artículo o una sección"
              data-testid="ai-article-filter"
            />
            <div class="chips">
              <button
                v-for="a in shownArticles.list"
                :key="a.id"
                class="chip"
                :title="a.sourceName"
                :aria-pressed="articleIds.includes(a.id)"
                data-testid="ai-article-chip"
                @click="action === 'explain_article' ? (articleIds = [a.id]) : (articleIds = articleIds.includes(a.id) ? articleIds.filter((x) => x !== a.id) : [...articleIds, a.id])"
              >
                {{ articleName(a) }}
              </button>
            </div>
            <p v-if="shownArticles.hidden" class="hint" data-testid="ai-article-more">
              Hay {{ shownArticles.hidden }} más. Escriba arriba para encontrar el que busca.
            </p>
            <p v-else-if="articleFilter.trim() && !matchingArticles.length" class="hint">Ninguno coincide con «{{ articleFilter.trim() }}».</p>
          </template>
          <p v-else class="hint">
            No hay artículos guardados. Sin artículos, la IA no citará ninguna norma.
            <a href="#" @click.prevent="choose('law')">Buscar y guardar artículos</a>
          </p>
        </div>

        <!-- Mejorar una presentación -->
        <template v-if="action === 'improve_text'">
          <label class="field">
            <span>¿Qué presentación quiere mejorar?</span>
            <select v-model="presId" class="select" data-testid="ai-presentation">
              <option v-for="p in presentations" :key="p.id" :value="p.id">{{ p.title }}{{ p.kind === 'slides' ? ' (diapositivas propias)' : '' }}</option>
            </select>
          </label>
          <p v-if="!presentations.length" class="hint">Todavía no hay presentaciones. Agregue un PDF o un PowerPoint en Materiales, o cree diapositivas.</p>
          <div v-if="presentation?.kind === 'pdf'" class="row">
            páginas <input v-model.number="pageFrom" type="number" min="1" class="input" style="width: 80px" /> a
            <input v-model.number="pageTo" type="number" min="1" class="input" style="width: 80px" />
            <button class="btn" @click="loadPresentationText">Leer esas páginas</button>
          </div>
        </template>
        <label v-if="usesText" class="field">
          <span>{{ action === 'improve_text' ? 'Texto que se enviará (puede editarlo)' : 'Material de apoyo (opcional)' }}</span>
          <textarea v-model="text" class="textarea" rows="5" />
        </label>

        <div class="row">
          <button class="btn btn-primary btn-lg" :disabled="!canGenerate" data-testid="ai-run" @click="ask">
            <Sparkles :size="20" /> {{ running ? 'Generando…' : goal === 'full_class' ? `Proponer ${STEPS[step - 1].toLowerCase()}` : 'Generar' }}
          </button>
          <button v-if="running" class="btn" @click="cancel">Cancelar</button>
          <button v-if="goal === 'full_class' && step > 1 && !running" class="btn btn-ghost" data-testid="ai-skip" @click="skip">
            <SkipForward :size="18" /> Saltar este paso
          </button>
          <span v-if="running" class="subtle">{{ waitMessage }}</span>
        </div>
      </section>

      <!-- Resultados -->
      <section v-if="result?.plan.length" class="card col" data-testid="ai-plan">
        <div class="row"><h2 class="spacer">Plan propuesto</h2><span class="badge badge-warn">Borrador para revisar</span></div>
        <table class="table">
          <thead><tr><th>Parte</th><th>Tipo</th><th>Min</th><th>Ideas</th></tr></thead>
          <tbody>
            <tr v-for="(b, i) in result.plan" :key="i"><td>{{ b.title }}</td><td>{{ blockKinds[b.kind] }}</td><td>{{ b.minutes }}</td><td class="small">{{ b.ideas }}</td></tr>
          </tbody>
        </table>
        <div class="row">
          <button class="btn btn-primary btn-lg" data-testid="ai-create-class" @click="createClassFromPlan">Crear la clase y seguir con las diapositivas</button>
          <button class="btn" @click="ask">Proponer otro plan</button>
        </div>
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
        <div class="row">
          <button class="btn btn-primary btn-lg" data-testid="ai-create-deck" @click="createDeckFromDraft">
            {{ goal === 'full_class' ? 'Agregarlas a la clase y seguir con las preguntas' : classId ? `Crear y agregar a «${blockTitle}»` : 'Crear la presentación y editarla' }}
          </button>
          <button class="btn" @click="ask">Proponer otras</button>
        </div>
      </section>

      <section v-if="drafts.length" class="card col" data-testid="ai-drafts">
        <div class="row">
          <h2 class="spacer">Preguntas propuestas ({{ drafts.length }})</h2>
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
        <div class="row">
          <button class="btn btn-primary btn-lg" data-testid="ai-save" @click="saveDrafts">
            {{ goal === 'full_class' ? 'Agregarlas a la clase y terminar' : classId ? `Guardar y agregar a «${blockTitle}»` : 'Guardar como borrador' }}
          </button>
          <button class="btn" @click="ask">Proponer otras</button>
        </div>
      </section>

      <section v-if="result && (result.text || result.items.length)" class="card col" data-testid="ai-text">
        <h2>Resultado</h2>
        <p v-if="result.text" style="white-space: pre-wrap">{{ result.text }}</p>
        <ul v-if="result.items.length"><li v-for="(it, i) in result.items" :key="i">{{ it }}</li></ul>
        <div class="row">
          <button class="btn" @click="copyOut"><Copy :size="18" /> Copiar</button>
          <button class="btn" @click="exportOut"><Download :size="18" /> Exportar resumen</button>
        </div>
      </section>
    </template>

    <Modal v-if="confirmRemote" title="Enviar a la IA en línea" @close="confirmRemote = false">
      <p>Se enviará a Google (Gemini): <strong>{{ sendSummary }}</strong>.</p>
      <p class="small muted">No incluya datos personales de alumnos. Si prefiere que nada salga del equipo, use la IA local (Ollama).</p>
      <template #footer>
        <button class="btn" @click="confirmRemote = false">Cancelar</button>
        <button class="btn btn-primary" data-testid="ai-confirm-send" @click="run">Enviar</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.goals {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
  gap: 14px;
}
.goal {
  display: grid;
  gap: 8px;
  justify-items: start;
  text-align: left;
  cursor: pointer;
  font: inherit;
  color: inherit;
  padding: 18px;
  transition: border-color 0.15s, box-shadow 0.15s;
}
.goal:hover {
  border-color: var(--blue);
  box-shadow: 0 0 0 1px var(--blue);
}
.goal strong {
  font-size: 17px;
}
.steps {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  list-style: none;
  padding: 0;
  margin: 0;
}
.steps li {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 14px;
  border-radius: 999px;
  background: var(--surface-2);
  color: var(--muted);
  font-weight: 600;
}
.steps li.current {
  background: var(--blue);
  color: #fff;
}
.steps li.done {
  background: var(--blue-50);
  color: var(--blue);
}
.step-n {
  display: inline-grid;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.25);
  font-size: 13px;
}
</style>
