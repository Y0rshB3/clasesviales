<script setup lang="ts">
// Traer las páginas de un PowerPoint o PDF al editor de diapositivas: igual que el
// original, como texto editable o como un borrador que ordena la IA.
import { computed, onMounted, ref, watch } from 'vue'
import { FileUp, Images, Sparkles, Type, WandSparkles } from 'lucide-vue-next'
import type { Resource, Slide } from '@shared/types'
import { platform } from '@shared/platform'
import { extractPageLines, pageCount } from '@shared/pdf'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { useAi } from '@/composables/useAi'
import { cleanPages, pagesText, pageToSlide } from '@/lib/pageSlides'
import { fileFilters } from '@/texts/es'
import Modal from './Modal.vue'

type Mode = 'page' | 'ai_texts' | 'text' | 'ai'

const props = defineProps<{ room: number }>()
const emit = defineEmits<{ done: [slides: Slide[], sourceTitle: string]; close: [] }>()
const ui = useUi()
const { importPaths } = useImport()
const ai = useAi()

const pdfs = ref<Resource[]>([])
const chosenId = ref('')
const pages = ref(0)
const from = ref(1)
const to = ref(1)
const mode = ref<Mode>('page')
const aiCount = ref(8)
const consent = ref(false)
const aiReady = ref<boolean | null>(null)
const busy = ref('')

const chosen = computed(() => pdfs.value.find((p) => p.id === chosenId.value) ?? null)
const count = computed(() => Math.max(0, to.value - from.value + 1))
const fromPowerPoint = computed(() => !!chosen.value?.originalName && /\.(pptx?|ppsx?|odp)$/i.test(chosen.value.originalName))

onMounted(async () => {
  pdfs.value = (await ui.attempt(() => api.resources.list({ kind: 'pdf', includeSources: true }))) ?? []
  // Sin avisos: solo para saber si ofrecer la IA y si es en línea.
  aiReady.value = !!(await ai.ready({ quiet: true }))
})

watch(chosenId, async (id) => {
  pages.value = 0
  if (!id) return
  const n = chosen.value?.pageCount || (await ui.attempt(() => pageCount(id))) || 0
  pages.value = n
  from.value = 1
  to.value = Math.min(n, props.room)
  aiCount.value = Math.min(15, Math.max(3, Math.min(n, 8)))
})
watch(mode, () => (consent.value = false))

async function pickFile() {
  const paths = await platform.pickFiles(fileFilters.presentations, false)
  if (!paths.length) return
  busy.value = /\.(pptx?|ppsx?|odp)$/i.test(paths[0]) ? 'Convirtiendo el PowerPoint… puede tardar unos segundos.' : 'Agregando el PDF…'
  // Queda dentro de esta presentación: en Materiales no aparece aparte.
  const added = await importPaths(paths, null, { quiet: true, forSlides: true })
  busy.value = ''
  const r = added[0]
  if (!r) return
  if (r.kind !== 'pdf') return ui.toast('Elija un PowerPoint o un PDF.', 'error')
  pdfs.value = [r, ...pdfs.value.filter((p) => p.id !== r.id)]
  chosenId.value = r.id
}

function blank(): Slide {
  return { id: crypto.randomUUID(), layout: 'page', title: '', body: '', imageId: null, leftTitle: '', left: '', rightTitle: '', right: '', notes: '', pdfId: null, pdfPage: 0, texts: [], aspect: 0 }
}
const pageSlide = (n: number): Slide => ({ ...blank(), pdfId: chosenId.value, pdfPage: n })

const problem = computed(() => {
  if (!chosen.value || !pages.value) return 'Elija la presentación.'
  if (from.value < 1 || to.value > pages.value || from.value > to.value) return `Elija páginas entre 1 y ${pages.value}.`
  if (mode.value !== 'ai' && count.value > props.room) return `Caben ${props.room} diapositivas más en esta presentación: elija menos páginas.`
  if (usesAi.value && !aiReady.value) return 'La IA no está lista.'
  if (usesAi.value && ai.status.value?.remote && !consent.value) return 'Marque que acepta enviar el texto.'
  return ''
})
const usesAi = computed(() => mode.value === 'ai' || mode.value === 'ai_texts')
/** PowerPoint guardado: sus textos se editan sobre el diseño. */
const editable = computed(() => !!chosen.value?.editableTexts)
watch(editable, (e) => {
  if (!e && mode.value === 'ai_texts') mode.value = 'page'
})

/** Páginas tal cual; si es un PowerPoint, con sus textos listos para editar. */
async function originalSlides(): Promise<Slide[]> {
  const base = Array.from({ length: count.value }, (_, i) => pageSlide(from.value + i))
  if (!editable.value) return base
  busy.value = 'Preparando los textos para editarlos sobre el diseño… (la primera vez puede tardar un poco)'
  const l = await ui.attempt(() => api.slides.pptxLayout(chosenId.value))
  if (!l) return base
  if (l.slides.length !== pages.value) {
    ui.toast('Algunas diapositivas del PowerPoint no coinciden con sus páginas: revise los textos.', 'info')
  }
  return base.map((s) => ({ ...s, texts: (l.slides[s.pdfPage - 1] ?? []).map((t) => ({ ...t })), aspect: l.aspect }))
}

/** La IA mejora los textos de cada diapositiva en su lugar (el diseño no cambia). */
async function improveAll(slides: Slide[]) {
  const withTexts = slides.filter((s) => s.texts.length)
  let done = 0
  for (const [i, s] of withTexts.entries()) {
    busy.value = `La IA mejora los textos: diapositiva ${i + 1} de ${withTexts.length}… ${ai.waitMessage()}`
    const r = await ai.run({ action: 'improve_texts', text: JSON.stringify(s.texts.map(({ id, text }) => ({ id, text }))) })
    if (!r) break // cancelado o con error: lo demás queda como el original
    const map = new Map(r.texts.map((t) => [t.id, t.text]))
    for (const t of s.texts) if (map.has(t.id)) t.text = map.get(t.id)!
    done++
  }
  return done
}

/** Texto limpio de las páginas elegidas. Se lee todo el documento para reconocer encabezados y pies repetidos. */
async function readPages(): Promise<string[][]> {
  const all = await extractPageLines(chosenId.value, 1, pages.value, (d, t) => (busy.value = `Leyendo la presentación… página ${d} de ${t}`))
  return cleanPages(all).slice(from.value - 1, to.value)
}

async function go() {
  if (problem.value || !chosen.value) return
  const title = chosen.value.title
  try {
    if (mode.value === 'page' || mode.value === 'ai_texts') {
      const slides = await originalSlides()
      if (mode.value === 'ai_texts') {
        const done = await improveAll(slides)
        if (done) ui.toast(`La IA mejoró los textos de ${done === 1 ? '1 diapositiva' : `${done} diapositivas`}, sin cambiar el diseño. Revíselos: es un borrador.`, 'info', undefined, 9000)
      }
      emit('done', slides, title)
      return
    }
    const texts = await readPages()
    if (mode.value === 'text') {
      let images = 0
      const slides = texts.map((lines, i) => {
        const t = pageToSlide(lines, { cover: from.value + i === 1 })
        if (!t) {
          images++
          return pageSlide(from.value + i)
        }
        return { ...blank(), layout: t.layout, title: t.title, body: t.body, notes: t.notes }
      })
      if (images) ui.toast(`${images === 1 ? 'Una página solo tenía imágenes: se trajo' : `${images} páginas solo tenían imágenes: se trajeron`} igual que el original.`, 'info')
      emit('done', slides, title)
      return
    }
    const { text, cut } = pagesText(texts, from.value)
    if (!text) return ui.toast('Estas páginas no tienen texto (solo imágenes): tráigalas «Igual que el original».', 'error')
    if (cut) ui.toast('La presentación es larga: la IA leyó solo las primeras páginas.', 'info')
    busy.value = ai.waitMessage()
    const r = await ai.run({ action: 'slides', topic: title, text, count: aiCount.value })
    if (!r?.slides.length) return
    emit('done', r.slides.slice(0, props.room), title)
    ui.toast('Borrador de la IA: revise cada diapositiva antes de usarla en clase.', 'info', undefined, 8000)
  } finally {
    busy.value = ''
  }
}

async function close() {
  if (ai.running.value) await ai.cancel()
  emit('close')
}

const modes = computed<{ id: Mode; icon: typeof Images; title: string; desc: string; keeps: boolean }[]>(() => [
  {
    id: 'page',
    icon: Images,
    title: 'Igual que el original',
    desc: editable.value
      ? 'Cada página tal cual, con su diseño. Sus textos se cambian ahí mismo, sobre el diseño.'
      : 'Cada página tal cual, con sus imágenes y colores. Puede agregarle notas privadas.',
    keeps: true,
  },
  ...(editable.value
    ? [
        {
          id: 'ai_texts' as Mode,
          icon: WandSparkles,
          title: 'Que la IA mejore los textos',
          desc: 'Igual que el original, pero la IA reescribe los textos más claros, cada uno en su lugar. Es un borrador.',
          keeps: true,
        },
      ]
    : []),
  {
    id: 'text',
    icon: Type,
    title: 'En el diseño de Aula Digital',
    desc: 'Toma solo el texto de cada página y lo pone en título y viñetas, con el diseño simple de Aula Digital.',
    keeps: false,
  },
  {
    id: 'ai',
    icon: Sparkles,
    title: 'Que la IA arme diapositivas nuevas',
    desc: 'La IA lee el texto y propone diapositivas nuevas con el diseño de Aula Digital, sin agregar datos.',
    keeps: false,
  },
])
</script>

<template>
  <Modal title="Importar un PowerPoint o PDF" wide @close="close">
    <div class="col" style="gap: 18px" data-testid="import-slides">
      <section class="col" style="gap: 8px">
        <h3 class="step">1. ¿Qué presentación?</h3>
        <div class="row" style="flex-wrap: wrap">
          <button class="btn btn-primary" data-testid="import-pick-file" :disabled="!!busy" @click="pickFile"><FileUp :size="18" /> Elegir un archivo…</button>
          <template v-if="pdfs.length">
            <span class="subtle">o una de sus presentaciones:</span>
            <select v-model="chosenId" class="select" style="max-width: 360px" aria-label="Una de sus presentaciones" data-testid="import-source">
              <option value="">Elegir…</option>
              <option v-for="p in pdfs" :key="p.id" :value="p.id">{{ p.title }}{{ p.pageCount ? ` · ${p.pageCount} págs.` : '' }}</option>
            </select>
          </template>
        </div>
        <p class="hint">
          Un PowerPoint se convierte solo (con PowerPoint o LibreOffice). Queda guardado dentro de esta presentación: en Materiales se ve una sola
          tarjeta, la de la presentación.
        </p>
      </section>

      <template v-if="chosen && pages">
        <section class="col" style="gap: 8px">
          <h3 class="step">2. ¿Qué páginas?</h3>
          <div class="row" style="flex-wrap: wrap">
            <span>Desde la</span>
            <input v-model.number="from" type="number" min="1" :max="pages" class="input num" aria-label="Desde la página" data-testid="import-from" />
            <span>hasta la</span>
            <input v-model.number="to" type="number" min="1" :max="pages" class="input num" aria-label="Hasta la página" data-testid="import-to" />
            <span class="subtle">de {{ pages }} {{ fromPowerPoint ? 'diapositivas del PowerPoint' : 'páginas' }}</span>
          </div>
        </section>

        <section class="col" style="gap: 8px">
          <h3 class="step">3. ¿Cómo quiere traerlas?</h3>
          <div class="modes" role="radiogroup" aria-label="Cómo traerlas">
            <label v-for="m in modes" :key="m.id" class="mode" :class="{ on: mode === m.id }" :data-testid="`import-mode-${m.id}`">
              <input v-model="mode" type="radio" :value="m.id" class="sr-only" />
              <component :is="m.icon" :size="22" />
              <strong>{{ m.title }}</strong>
              <span class="small muted">{{ m.desc }}</span>
              <span class="badge" :class="m.keeps ? 'badge-ok' : 'badge-warn'" style="justify-self: start">
                {{ m.keeps ? 'Conserva su diseño' : 'Cambia el diseño' }}
              </span>
            </label>
          </div>
          <template v-if="usesAi">
            <p v-if="aiReady === false" class="notice notice-warn small">
              La IA no está lista. Configúrela en <RouterLink to="/ajustes">Ajustes → Asistente IA</RouterLink> (es gratis) o elija otra forma.
            </p>
            <template v-else>
              <label v-if="mode === 'ai'" class="row" style="gap: 8px">
                <span>¿Cuántas diapositivas, más o menos?</span>
                <select v-model.number="aiCount" class="select" style="width: 90px" data-testid="import-ai-count">
                  <option v-for="n in 13" :key="n" :value="n + 2">{{ n + 2 }}</option>
                </select>
              </label>
              <label v-if="ai.status.value?.remote" class="check notice small">
                <input v-model="consent" type="checkbox" data-testid="import-consent" />
                <span>Acepto enviar a Google (Gemini) el texto de las páginas {{ from }} a {{ to }}. No incluya datos personales de alumnos.</span>
              </label>
              <p v-else class="hint">La IA de este equipo lee el texto: nada sale del computador.</p>
            </template>
          </template>
        </section>
      </template>

      <p v-if="busy" class="notice small" data-testid="import-busy">{{ busy }}</p>
    </div>
    <template #footer>
      <span v-if="problem && chosen" class="subtle small spacer">{{ problem }}</span>
      <button class="btn" @click="close">Cancelar</button>
      <button class="btn btn-primary" :disabled="!!problem || !!busy" data-testid="import-run" @click="go">
        {{ mode === 'ai' ? 'Pedir el borrador a la IA' : mode === 'ai_texts' ? 'Traer y mejorar los textos' : `Traer ${count === 1 ? '1 diapositiva' : `${count} diapositivas`}` }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.step {
  margin: 0;
  font-size: 16px;
}
.num {
  width: 80px;
}
.modes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
  gap: 10px;
}
.mode {
  display: grid;
  gap: 6px;
  align-content: start;
  padding: 14px;
  border: 2px solid var(--border);
  border-radius: 12px;
  cursor: pointer;
  background: var(--surface);
  color: var(--text);
}
.mode:hover {
  border-color: var(--border-strong);
}
.mode.on {
  border-color: var(--blue);
  background: var(--blue-50);
}
.mode.on svg {
  color: var(--blue);
}
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
}
</style>
