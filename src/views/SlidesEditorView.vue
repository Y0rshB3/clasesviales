<script setup lang="ts">
// Editor de diapositivas simples. La vista previa es EXACTAMENTE lo que verá el
// proyector (mismo componente). Se guarda solo.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowDown, ArrowLeft, ArrowUp, Copy, Download, FileUp, Image as ImageIcon, NotebookPen, Plus, RotateCcw, Sparkles, Trash2, Type, Upload, WandSparkles } from 'lucide-vue-next'
import AudienceStage from '@shared/components/AudienceStage.vue'
import type { AudienceView, Resource, Slide, SlideDeck, SlideLayout, SlideTextBox, SlideTheme } from '@shared/types'
import { toPublic } from '@shared/slides'
import { platform } from '@shared/platform'
import { extractPageLines } from '@shared/pdf'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { useAi } from '@/composables/useAi'
import { cleanPages, pageToSlide, slideText } from '@/lib/pageSlides'
import { fileFilters, slideLayouts, slideThemes } from '@/texts/es'
import ImportSlidesDialog from '@/components/ImportSlidesDialog.vue'
import Modal from '@/components/Modal.vue'

const props = defineProps<{ id: string }>()
const route = useRoute()
const router = useRouter()
const ui = useUi()
const { importPaths } = useImport()
const ai = useAi()
const MAX_SLIDES = 200

const title = ref('')
const deck = ref<SlideDeck | null>(null)
const selected = ref(0)
const images = ref<Resource[]>([])
const saving = ref<'idle' | 'saving' | 'saved'>('idle')
const loaded = ref(false)
const back = computed(() => (typeof route.query.volver === 'string' ? route.query.volver : '/materiales'))
/** Nombres de los PDF y PowerPoint usados como «Página original». */
const pdfTitles = ref<Record<string, string>>({})
/** PDF de PowerPoint cuyo .pptx está guardado (sus textos se pueden editar). */
const pdfEditable = ref<Record<string, boolean>>({})

async function loadPdfTitles() {
  const list = (await ui.attempt(() => api.resources.list({ kind: 'pdf', includeSources: true }))) ?? []
  pdfTitles.value = Object.fromEntries(list.map((r) => [r.id, r.title]))
  pdfEditable.value = Object.fromEntries(list.map((r) => [r.id, r.editableTexts]))
}

onMounted(async () => {
  const doc = await ui.attempt(() => api.slides.get(props.id))
  if (doc) {
    title.value = doc.resource.title
    deck.value = doc.deck
  }
  images.value = (await ui.attempt(() => api.resources.list({ kind: 'image' }))) ?? []
  await loadPdfTitles()
  loaded.value = true
})

// ---------- Guardado automático ----------
let timer: number | undefined
let pending = false
async function save() {
  if (!deck.value) return
  pending = false
  saving.value = 'saving'
  const r = await ui.attempt(() => api.slides.save(props.id, title.value, deck.value!))
  saving.value = r ? 'saved' : 'idle'
}
function scheduleSave() {
  if (!loaded.value) return
  pending = true
  saving.value = 'saving'
  window.clearTimeout(timer)
  timer = window.setTimeout(save, 600)
}
watch(deck, scheduleSave, { deep: true })
watch(title, scheduleSave)
onBeforeUnmount(() => {
  window.clearTimeout(timer)
  if (pending) void save()
})

// ---------- Diapositivas ----------
const current = computed<Slide | null>(() => deck.value?.slides[selected.value] ?? null)

function blank(layout: SlideLayout): Slide {
  return { id: crypto.randomUUID(), layout, title: '', body: '', imageId: null, leftTitle: '', left: '', rightTitle: '', right: '', notes: '', pdfId: null, pdfPage: 0, texts: [], aspect: 0 }
}

function add(layout: SlideLayout) {
  if (!deck.value) return
  const s = blank(layout)
  if (layout === 'compare') {
    s.leftTitle = 'Antes'
    s.rightTitle = 'Después'
  }
  deck.value.slides.splice(selected.value + 1, 0, s)
  selected.value = Math.min(selected.value + 1, deck.value.slides.length - 1)
}

function duplicate() {
  if (!deck.value || !current.value) return
  deck.value.slides.splice(selected.value + 1, 0, { ...current.value, id: crypto.randomUUID() })
  selected.value++
}

function move(delta: number) {
  const d = deck.value
  if (!d) return
  const to = selected.value + delta
  if (to < 0 || to >= d.slides.length) return
  const [s] = d.slides.splice(selected.value, 1)
  d.slides.splice(to, 0, s)
  selected.value = to
}

function remove() {
  const d = deck.value
  if (!d || d.slides.length <= 1) return ui.toast('La presentación necesita al menos una diapositiva.', 'info')
  const index = selected.value
  const [removed] = d.slides.splice(index, 1)
  selected.value = Math.max(0, index - 1)
  ui.toast('Diapositiva eliminada.', 'info', {
    label: 'Deshacer',
    run: () => {
      d.slides.splice(index, 0, removed)
      selected.value = index
    },
  })
}

function setTheme(t: SlideTheme) {
  if (deck.value) deck.value.theme = t
}

async function addImage() {
  const paths = await platform.pickFiles(fileFilters.images, false)
  const added = await importPaths(paths, null, { quiet: true })
  if (added[0] && current.value) {
    images.value = [added[0], ...images.value.filter((i) => i.id !== added[0].id)]
    current.value.imageId = added[0].id
  }
}

function viewOf(s: Slide, i: number): AudienceView {
  return {
    revision: 1,
    stage: { type: 'slide', index: i + 1, total: deck.value?.slides.length ?? 1, slide: toPublic(s, deck.value?.theme ?? 'blue') },
  }
}

async function duplicateDeck() {
  const r = await ui.attempt(() => api.slides.duplicate(props.id))
  if (r) router.push(`/diapositivas/${r.id}`)
}

// «Página original» se crea al importar, no desde estos botones.
const layouts = (Object.entries(slideLayouts) as [SlideLayout, { label: string; hint: string }][]).filter(([l]) => l !== 'page')

// ---------- Importar un PowerPoint o PDF ----------
const importing = ref(false)
const room = computed(() => MAX_SLIDES - (untouched() ? 0 : (deck.value?.slides.length ?? 0)))

/** Presentación recién creada: solo la portada sin tocar. Al importar, se reemplaza. */
function untouched(): boolean {
  const ss = deck.value?.slides ?? []
  const s = ss[0]
  return ss.length === 1 && s.layout === 'title' && !s.body && !s.notes && (!s.title || s.title === title.value || s.title === 'Nueva presentación')
}

async function onImported(slides: Slide[], sourceTitle: string) {
  importing.value = false
  const d = deck.value
  if (!d || !slides.length) return
  const before = d.slides.slice()
  const beforeTitle = title.value
  const beforeSelected = selected.value
  if (untouched()) {
    d.slides.splice(0, 1, ...slides)
    selected.value = 0
  } else {
    d.slides.splice(selected.value + 1, 0, ...slides)
    selected.value = selected.value + 1
  }
  if (!title.value.trim() || title.value === 'Nueva presentación') title.value = sourceTitle
  await loadPdfTitles()
  ui.toast(`Se ${slides.length === 1 ? 'agregó 1 diapositiva' : `agregaron ${slides.length} diapositivas`}.`, 'ok', {
    label: 'Deshacer',
    run: () => {
      d.slides.splice(0, d.slides.length, ...before)
      title.value = beforeTitle
      selected.value = beforeSelected
    },
  })
}

// ---------- Página original ----------
/** Texto limpio de cada página por PDF: se mira todo el documento para quitar encabezados y pies repetidos. */
const pdfText = new Map<string, Promise<string[][] | undefined>>()
async function pageLines(s: Slide): Promise<string[]> {
  const id = s.pdfId
  if (!id) return []
  if (!pdfText.has(id)) pdfText.set(id, ui.attempt(async () => cleanPages(await extractPageLines(id, 1, MAX_SLIDES * 5))))
  const pages = await pdfText.get(id)
  if (!pages) pdfText.delete(id)
  return pages?.[s.pdfPage - 1] ?? []
}

async function toEditable() {
  const s = current.value
  if (!s || s.layout !== 'page') return
  // De un PowerPoint: sus propios textos (el más grande es el título).
  const fromBoxes = s.texts.length
    ? (() => {
        const sorted = [...s.texts].sort((a, b) => b.size - a.size)
        const [head, ...rest] = sorted
        const lines = rest.sort((a, b) => a.y - b.y || a.x - b.x).flatMap((b) => b.text.split('\n')).filter((l) => l.trim())
        return { layout: (selected.value === 0 ? 'title' : 'bullets') as SlideLayout, title: head.text.replace(/\n/g, ' '), body: lines.join('\n'), notes: '' }
      })()
    : null
  const t = fromBoxes ?? pageToSlide(await pageLines(s), { cover: selected.value === 0 })
  if (!t) return ui.toast('Esta página no tiene texto (solo imágenes). Déjela igual que el original o escriba el texto en una diapositiva nueva.', 'info', undefined, 8000)
  const old = { ...s }
  Object.assign(s, { layout: t.layout, title: t.title, body: t.body, notes: [s.notes, t.notes].filter(Boolean).join('\n\n'), pdfId: null, pdfPage: 0, texts: [], aspect: 0 })
  ui.toast('La página ahora es texto que puede editar.', 'ok', { label: 'Deshacer', run: () => void Object.assign(s, old) })
}

// ---------- Textos de un PowerPoint, ahí mismo ----------
const activeBox = ref<string | null>(null)
watch(selected, () => (activeBox.value = null))
const editState = computed(() => {
  const s = current.value
  return s?.layout === 'page' && s.texts.length ? { boxes: s.texts, active: activeBox.value } : undefined
})
function onBoxChange(id: string, text: string) {
  const b = current.value?.texts.find((t) => t.id === id)
  if (b) b.text = text
}
function restoreBox(b: SlideTextBox) {
  b.text = b.original
}
const editedCount = (s: Slide) => s.texts.filter((t) => t.text !== t.original).length
const boxLabel = (b: SlideTextBox) => (b.original.split('\n')[0] || 'Texto').slice(0, 40)

/** Páginas de un PowerPoint guardado que todavía no tienen sus textos editables. */
const preparing = ref(false)
async function makeEditable() {
  const s = current.value
  const d = deck.value
  if (!s?.pdfId || !d) return
  preparing.value = true
  const l = await ui.attempt(() => api.slides.pptxLayout(s.pdfId!))
  preparing.value = false
  if (!l) return
  let n = 0
  for (const x of d.slides) {
    if (x.layout === 'page' && x.pdfId === s.pdfId && !x.texts.length) {
      x.texts = (l.slides[x.pdfPage - 1] ?? []).map((t) => ({ ...t }))
      x.aspect = l.aspect
      n++
    }
  }
  ui.toast(n === 1 ? 'Listo: toque un texto de la diapositiva para cambiarlo.' : `Listo: los textos de ${n} páginas se pueden editar.`, 'ok')
}

/** Descargar como PowerPoint (.pptx), para seguir en PowerPoint o LibreOffice Impress. */
const canExport = computed(() => !!deck.value?.slides.some((s) => s.layout === 'page' && s.texts.length))
async function exportPptx() {
  window.clearTimeout(timer)
  await save()
  const path = await platform.pickSavePath(`${title.value || 'Presentación'}.pptx`, [{ name: 'PowerPoint', extensions: ['pptx'] }])
  if (!path) return
  const r = await ui.attempt(() => api.slides.exportPptx(props.id, path))
  if (!r) return
  const extra = r.others ? ' Las diapositivas propias de Aula Digital no se incluyen.' : ''
  ui.toast(`PowerPoint guardado (${r.edited === 1 ? '1 texto cambiado' : `${r.edited} textos cambiados`}). Ábralo con PowerPoint o LibreOffice Impress.${extra}`, 'ok', undefined, 9000)
}

// ---------- Mejorar con IA ----------
const proposal = ref<{ slide: Slide; targetId: string } | null>(null)
/** Propuesta de la IA para los textos de un PowerPoint: mismo diseño, textos nuevos. */
const textsProposal = ref<{ slideId: string; texts: Record<string, string> } | null>(null)
const textsPreview = computed<Slide | null>(() => {
  const p = textsProposal.value
  const s = deck.value?.slides.find((x) => x.id === p?.slideId)
  if (!p || !s) return null
  return { ...s, texts: s.texts.map((t) => ({ ...t, text: p.texts[t.id] ?? t.text })) }
})

async function improveTexts(s: Slide) {
  const sent = s.texts.map(({ id, text }) => ({ id, text }))
  if (!(await ai.ready())) return
  if (!(await ai.consent(`los textos de esta diapositiva (${sent.reduce((n, t) => n + t.text.length, 0)} caracteres)`))) return
  const r = await ai.run({ action: 'improve_texts', text: JSON.stringify(sent) })
  if (!r?.texts.length) return
  textsProposal.value = { slideId: s.id, texts: Object.fromEntries(r.texts.map((t) => [t.id, t.text])) }
}
function useTextsProposal() {
  const p = textsProposal.value
  textsProposal.value = null
  const s = deck.value?.slides.find((x) => x.id === p?.slideId)
  if (!p || !s) return
  const before = s.texts.map((t) => ({ ...t }))
  for (const t of s.texts) if (p.texts[t.id] != null) t.text = p.texts[t.id]
  ui.toast('Se usaron los textos de la IA. El diseño no cambió.', 'ok', { label: 'Deshacer', run: () => void (s.texts = before) })
}

async function improveWithAi() {
  const s = current.value
  if (!s) return
  if (s.layout === 'page' && s.texts.length) return improveTexts(s)
  const text = s.layout === 'page' ? (await pageLines(s)).join('\n') : slideText(s)
  if (!text.trim()) {
    return ui.toast(
      s.layout === 'page' ? 'Esta página no tiene texto (solo imágenes): la IA no tiene qué mejorar.' : 'Escriba algo en la diapositiva para que la IA lo mejore.',
      'info',
    )
  }
  if (!(await ai.ready())) return
  if (!(await ai.consent(`el texto de esta diapositiva (${text.length} caracteres)`))) return
  const r = await ai.run({ action: 'improve_slide', text })
  const p = r?.slides[0]
  if (p) proposal.value = { slide: p, targetId: s.id }
}

function useProposal(asNew: boolean) {
  const d = deck.value
  const p = proposal.value
  proposal.value = null
  if (!d || !p) return
  const i = d.slides.findIndex((x) => x.id === p.targetId)
  const old = i >= 0 ? d.slides[i] : null
  const tip = p.slide.notes ? `Sugerencia de la IA: ${p.slide.notes}` : ''
  const fresh: Slide = { ...p.slide, id: crypto.randomUUID(), imageId: null, pdfId: null, pdfPage: 0, notes: tip }
  // Si tenía imagen, la conserva.
  if (old?.layout === 'image_text' && fresh.layout === 'bullets') Object.assign(fresh, { layout: 'image_text', imageId: old.imageId })
  if (asNew || !old) {
    const at = (i >= 0 ? i : selected.value) + 1
    d.slides.splice(at, 0, fresh)
    selected.value = at
    return
  }
  fresh.id = old.id
  fresh.notes = [old.notes, tip].filter(Boolean).join('\n\n')
  d.slides.splice(i, 1, fresh)
  ui.toast('Se usó la versión de la IA.', 'ok', {
    label: 'Deshacer',
    run: () => {
      const j = d.slides.findIndex((x) => x.id === old.id)
      if (j >= 0) d.slides.splice(j, 1, old)
    },
  })
}
</script>

<template>
  <div v-if="deck" class="se" data-testid="slides-editor">
    <header class="se-top">
      <RouterLink :to="back" class="btn btn-ghost btn-sm" data-testid="slides-back"><ArrowLeft :size="18" /> Volver</RouterLink>
      <input v-model="title" class="input input-title se-name" aria-label="Nombre de la presentación" data-testid="slides-title" />
      <span class="spacer" />
      <div class="chips" role="group" aria-label="Estilo">
        <button v-for="(label, t) in slideThemes" :key="t" class="chip" :aria-pressed="deck.theme === t" :data-testid="`theme-${t}`" @click="setTheme(t)">
          {{ label }}
        </button>
      </div>
      <span class="subtle" data-testid="save-state">{{ saving === 'saving' ? 'Guardando…' : saving === 'saved' ? 'Guardado ✓' : 'Se guarda solo' }}</span>
      <button class="btn btn-sm" data-testid="slides-import" @click="importing = true"><FileUp :size="16" /> Importar PowerPoint o PDF</button>
      <button v-if="canExport" class="btn btn-sm" data-testid="slides-export" @click="exportPptx"><Download :size="16" /> Descargar como PowerPoint</button>
      <button class="btn btn-sm" @click="duplicateDeck"><Copy :size="16" /> Duplicar</button>
    </header>

    <div class="se-body">
      <!-- Miniaturas -->
      <nav class="se-thumbs" aria-label="Diapositivas">
        <button
          v-for="(s, i) in deck.slides"
          :key="s.id"
          class="se-thumb"
          :class="{ 'is-selected': i === selected }"
          :aria-label="`Diapositiva ${i + 1}`"
          :data-testid="`slide-thumb-${i}`"
          @click="selected = i"
        >
          <span class="se-num">{{ i + 1 }}</span>
          <div class="se-mini"><AudienceStage :view="viewOf(s, i)" /></div>
        </button>
        <div class="se-add">
          <p class="subtle small">Agregar diapositiva</p>
          <button v-for="[l, info] in layouts" :key="l" class="btn btn-sm btn-block" style="justify-content: flex-start" :data-testid="`add-slide-${l}`" @click="add(l)">
            <Plus :size="16" /> {{ info.label }}
          </button>
        </div>
      </nav>

      <!-- Vista previa -->
      <section class="se-center">
        <div class="se-preview" data-testid="slide-preview">
          <AudienceStage v-if="current" :view="viewOf(current, selected)" :edit="editState" @activate="activeBox = $event" @change="onBoxChange" />
        </div>
        <div class="row">
          <span class="subtle">Diapositiva {{ selected + 1 }} de {{ deck.slides.length }} · así la verán los alumnos</span>
          <span class="spacer" />
          <button class="btn btn-sm" :disabled="selected === 0" aria-label="Mover antes" @click="move(-1)"><ArrowUp :size="16" /></button>
          <button class="btn btn-sm" :disabled="selected === deck.slides.length - 1" aria-label="Mover después" @click="move(1)"><ArrowDown :size="16" /></button>
          <button class="btn btn-sm" @click="duplicate"><Copy :size="16" /> Duplicar</button>
          <button class="btn btn-sm btn-ghost" data-testid="delete-slide" @click="remove"><Trash2 :size="16" /> Eliminar</button>
        </div>
      </section>

      <!-- Contenido -->
      <aside v-if="current" class="se-side card col">
        <div class="row" style="gap: 8px">
          <button class="btn btn-ai spacer" data-testid="slide-ai" :disabled="!!ai.running.value" @click="improveWithAi">
            <Sparkles :size="18" /> {{ ai.running.value ? 'La IA está trabajando…' : 'Mejorar con IA' }}
          </button>
          <button v-if="ai.running.value" class="btn btn-sm btn-ghost" @click="ai.cancel">Cancelar</button>
        </div>
        <p v-if="ai.running.value" class="hint" style="margin: 0">{{ ai.waitMessage() }}</p>

        <template v-if="current.layout === 'page'">
          <div class="notice small" data-testid="page-info">
            <span>
              Esta diapositiva muestra <strong>la página {{ current.pdfPage }}</strong> de
              «{{ (current.pdfId && pdfTitles[current.pdfId]) || 'su presentación' }}» tal cual, con sus imágenes.
            </span>
          </div>
          <p v-if="loaded && (!current.pdfId || !pdfTitles[current.pdfId])" class="notice notice-warn small" data-testid="page-missing">
            <span>No se encuentra la presentación de esta página. Si la envió a la papelera, restáurela y volverá a verse.</span>
          </p>
          <template v-if="current.texts.length">
            <p class="hint" style="margin: 0">
              <strong>Toque un texto en la diapositiva</strong> para cambiarlo ahí mismo, o escríbalo aquí. El diseño no cambia.
            </p>
            <div class="col" style="gap: 8px" data-testid="page-texts">
              <div v-for="b in current.texts" :key="b.id" class="pt-row" :class="{ 'is-active': activeBox === b.id }">
                <div class="row" style="gap: 6px">
                  <span class="small subtle spacer">{{ boxLabel(b) }}</span>
                  <button v-if="b.text !== b.original" class="btn btn-ghost btn-sm" data-testid="page-text-restore" @click="restoreBox(b)">
                    <RotateCcw :size="14" /> Restaurar
                  </button>
                </div>
                <textarea v-model="b.text" class="textarea" :rows="Math.min(4, b.text.split('\n').length + 1)" data-testid="page-text" @focus="activeBox = null" />
              </div>
            </div>
            <p v-if="editedCount(current)" class="small subtle" style="margin: 0">
              {{ editedCount(current) === 1 ? '1 texto cambiado' : `${editedCount(current)} textos cambiados` }}
            </p>
          </template>
          <template v-else>
            <button
              v-if="current.pdfId && pdfEditable[current.pdfId]"
              class="btn btn-primary btn-block"
              :disabled="preparing"
              data-testid="page-make-editable"
              @click="makeEditable"
            >
              <WandSparkles :size="16" /> {{ preparing ? 'Preparando los textos… (puede tardar un poco)' : 'Editar los textos sobre el diseño' }}
            </button>
            <p v-else class="hint" style="margin: 0">
              ¿Es de un PowerPoint? Para editar sus textos sobre el diseño, vuelva a agregar el archivo .pptx con «Importar PowerPoint o PDF» →
              «Elegir un archivo».
            </p>
            <label class="field">
              <span>Página</span>
              <input v-model.number="current.pdfPage" type="number" min="1" class="input" style="max-width: 120px" data-testid="page-number" />
            </label>
          </template>
          <button class="btn btn-block" data-testid="page-to-text" @click="toEditable"><Type :size="16" /> Pasar al diseño de Aula Digital</button>
          <p class="hint" style="margin: 0">Toma solo el texto y lo pone en el diseño simple de Aula Digital (las imágenes de la página no se conservan).</p>
        </template>

        <template v-else>
        <div class="field">
          <span>Diseño</span>
          <div class="se-layouts">
            <button
              v-for="[l, info] in layouts"
              :key="l"
              class="chip"
              :aria-pressed="current.layout === l"
              :title="info.hint"
              :data-testid="`layout-${l}`"
              @click="current.layout = l"
            >
              {{ info.label }}
            </button>
          </div>
        </div>
        <label class="field">
          <span>{{ current.layout === 'big_text' ? 'Idea clave' : 'Título' }}</span>
          <input v-model="current.title" class="input" data-testid="slide-title" />
        </label>
        <label v-if="current.layout !== 'compare'" class="field">
          <span>{{ current.layout === 'title' ? 'Subtítulo' : current.layout === 'big_text' ? 'Texto pequeño (opcional)' : 'Viñetas' }}</span>
          <textarea v-model="current.body" class="textarea" rows="6" data-testid="slide-body" />
          <small v-if="current.layout === 'bullets' || current.layout === 'image_text'" class="hint">Una idea por línea. Mejor frases cortas (máximo 5 o 6).</small>
        </label>
        <div v-if="current.layout === 'image_text'" class="field">
          <span>Imagen</span>
          <select v-model="current.imageId" class="select" data-testid="slide-image">
            <option :value="null">Sin imagen</option>
            <option v-for="img in images" :key="img.id" :value="img.id">{{ img.title }}</option>
          </select>
          <button class="btn btn-sm" style="justify-self: start" @click="addImage"><Upload :size="16" /> Agregar imagen nueva</button>
          <p v-if="!images.length" class="hint"><ImageIcon :size="14" /> Aún no hay imágenes en sus materiales.</p>
        </div>
        <template v-if="current.layout === 'compare'">
          <div class="grid grid-2">
            <label class="field"><span>Columna izquierda</span><input v-model="current.leftTitle" class="input" placeholder="Título" /></label>
            <label class="field"><span>Columna derecha</span><input v-model="current.rightTitle" class="input" placeholder="Título" /></label>
          </div>
          <div class="grid grid-2">
            <textarea v-model="current.left" class="textarea" rows="5" aria-label="Viñetas de la izquierda" data-testid="slide-left" />
            <textarea v-model="current.right" class="textarea" rows="5" aria-label="Viñetas de la derecha" data-testid="slide-right" />
          </div>
          <small class="hint">Una idea por línea en cada columna.</small>
        </template>
        </template>
        <div class="divider" />
        <label class="field">
          <span><NotebookPen :size="16" /> Notas privadas</span>
          <textarea v-model="current.notes" class="textarea" rows="4" placeholder="Solo usted las verá durante la clase." data-testid="slide-notes" />
        </label>
      </aside>
    </div>

    <ImportSlidesDialog v-if="importing" :room="room" @done="onImported" @close="importing = false" />

    <Modal v-if="textsProposal && textsPreview" title="Textos propuestos por la IA" wide @close="textsProposal = null">
      <div class="col" style="gap: 12px" data-testid="ai-texts-proposal">
        <p class="small muted" style="margin: 0">El diseño queda igual: solo cambian los textos. Es un borrador; revíselo y corrija lo que haga falta.</p>
        <div class="se-proposal"><AudienceStage :view="viewOf(textsPreview, selected)" /></div>
      </div>
      <template #footer>
        <button class="btn" @click="textsProposal = null">Descartar</button>
        <button class="btn btn-primary" data-testid="ai-texts-use" @click="useTextsProposal">Usar estos textos</button>
      </template>
    </Modal>

    <Modal v-if="proposal" title="Propuesta de la IA" wide @close="proposal = null">
      <div class="col" style="gap: 12px" data-testid="ai-proposal">
        <p class="small muted" style="margin: 0">Es un borrador: revíselo antes de usarlo en clase. Puede cambiar cualquier texto después.</p>
        <div class="se-proposal"><AudienceStage :view="viewOf(proposal.slide, selected)" /></div>
        <p v-if="proposal.slide.notes" class="hint" style="margin: 0"><NotebookPen :size="14" /> Sugerencia para usted: {{ proposal.slide.notes }}</p>
      </div>
      <template #footer>
        <button class="btn" @click="proposal = null">Descartar</button>
        <button class="btn" data-testid="ai-proposal-add" @click="useProposal(true)">Agregar como diapositiva nueva</button>
        <button class="btn btn-primary" data-testid="ai-proposal-use" @click="useProposal(false)">Usar en lugar de la actual</button>
      </template>
    </Modal>

    <Modal v-if="ai.pendingRemote.value" title="Enviar a la IA en línea" @close="ai.answerConsent(false)">
      <p>Se enviará a Google (Gemini): <strong>{{ ai.pendingRemote.value.summary }}</strong>.</p>
      <p class="small muted">No incluya datos personales de alumnos. Si prefiere que nada salga del equipo, use la IA local (Ollama).</p>
      <template #footer>
        <button class="btn" @click="ai.answerConsent(false)">Cancelar</button>
        <button class="btn btn-primary" data-testid="ai-confirm-send" @click="ai.answerConsent(true)">Enviar</button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.se {
  height: 100%;
  display: grid;
  grid-template-rows: auto 1fr;
}
.se-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 14px;
  padding: 12px 20px;
  background: var(--surface);
  border-bottom: 1px solid var(--border);
}
.se-body {
  display: grid;
  grid-template-columns: 210px minmax(0, 1fr) 360px;
  gap: 18px;
  padding: 16px 20px;
  min-height: 0;
}
.se-thumbs {
  overflow-y: auto;
  display: grid;
  gap: 10px;
  align-content: start;
  padding-right: 4px;
}
.se-thumb {
  display: flex;
  gap: 8px;
  align-items: flex-start;
  border: 0;
  background: none;
  padding: 4px;
  border-radius: 10px;
  cursor: pointer;
  font: inherit;
  color: var(--muted);
}
.se-thumb.is-selected {
  background: var(--blue-50);
  color: var(--blue);
}
.se-num {
  width: 18px;
  text-align: right;
  font-size: 13px;
  font-weight: 700;
}
.se-mini {
  flex: 1;
  aspect-ratio: 16 / 9;
  border-radius: 6px;
  overflow: hidden;
  border: 2px solid var(--border);
  pointer-events: none;
}
.se-thumb.is-selected .se-mini {
  border-color: var(--blue);
}
.se-add {
  display: grid;
  gap: 6px;
  margin-top: 6px;
}
.se-center {
  display: grid;
  gap: 12px;
  align-content: start;
  min-width: 0;
}
.se-preview {
  aspect-ratio: 16 / 9;
  border-radius: 12px;
  overflow: hidden;
  box-shadow: var(--shadow-lg);
  max-height: calc(100vh - 190px);
}
.se-side {
  overflow-y: auto;
  align-content: start;
}
.se-name {
  flex: 1 1 260px;
  max-width: 480px;
  min-width: 200px;
}
.se-top .chips {
  flex-wrap: nowrap;
}
.pt-row {
  display: grid;
  gap: 4px;
  padding: 6px;
  border-radius: 10px;
}
.pt-row.is-active {
  background: var(--blue-50);
}
.se-proposal {
  aspect-ratio: 16 / 9;
  border-radius: 12px;
  overflow: hidden;
  box-shadow: var(--shadow-lg);
}
.btn-ai {
  justify-content: center;
  border-color: #c4b5fd;
  background: #f5f3ff;
  color: #6d28d9;
}
.btn-ai:hover:not(:disabled) {
  background: #ede9fe;
}
:global([data-theme='dark']) .btn-ai {
  background: #2e1065;
  border-color: #5b21b6;
  color: #ddd6fe;
}
.se-layouts {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
</style>
