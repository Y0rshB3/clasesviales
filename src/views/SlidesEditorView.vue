<script setup lang="ts">
// Editor de diapositivas simples. La vista previa es EXACTAMENTE lo que verá el
// proyector (mismo componente). Se guarda solo.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowDown, ArrowLeft, ArrowUp, Copy, Image as ImageIcon, NotebookPen, Plus, Trash2, Upload } from 'lucide-vue-next'
import AudienceStage from '@shared/components/AudienceStage.vue'
import type { AudienceView, Resource, Slide, SlideDeck, SlideLayout, SlideTheme } from '@shared/types'
import { toPublic } from '@shared/slides'
import { platform } from '@shared/platform'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { fileFilters, slideLayouts, slideThemes } from '@/texts/es'

const props = defineProps<{ id: string }>()
const route = useRoute()
const router = useRouter()
const ui = useUi()
const { importPaths } = useImport()

const title = ref('')
const deck = ref<SlideDeck | null>(null)
const selected = ref(0)
const images = ref<Resource[]>([])
const saving = ref<'idle' | 'saving' | 'saved'>('idle')
const loaded = ref(false)
const back = computed(() => (typeof route.query.volver === 'string' ? route.query.volver : '/materiales'))

onMounted(async () => {
  const doc = await ui.attempt(() => api.slides.get(props.id))
  if (doc) {
    title.value = doc.resource.title
    deck.value = doc.deck
  }
  images.value = (await ui.attempt(() => api.resources.list({ kind: 'image' }))) ?? []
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
  return { id: crypto.randomUUID(), layout, title: '', body: '', imageId: null, leftTitle: '', left: '', rightTitle: '', right: '', notes: '' }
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

const layouts = Object.entries(slideLayouts) as [SlideLayout, { label: string; hint: string }][]
</script>

<template>
  <div v-if="deck" class="se" data-testid="slides-editor">
    <header class="se-top">
      <RouterLink :to="back" class="btn btn-ghost btn-sm" data-testid="slides-back"><ArrowLeft :size="18" /> Volver</RouterLink>
      <input v-model="title" class="input input-title" style="max-width: 520px" aria-label="Nombre de la presentación" data-testid="slides-title" />
      <span class="spacer" />
      <div class="chips" role="group" aria-label="Estilo">
        <button v-for="(label, t) in slideThemes" :key="t" class="chip" :aria-pressed="deck.theme === t" :data-testid="`theme-${t}`" @click="setTheme(t)">
          {{ label }}
        </button>
      </div>
      <span class="subtle" data-testid="save-state">{{ saving === 'saving' ? 'Guardando…' : saving === 'saved' ? 'Guardado ✓' : 'Se guarda solo' }}</span>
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
          <AudienceStage v-if="current" :view="viewOf(current, selected)" />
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
        <div class="divider" />
        <label class="field">
          <span><NotebookPen :size="16" /> Notas privadas</span>
          <textarea v-model="current.notes" class="textarea" rows="4" placeholder="Solo usted las verá durante la clase." data-testid="slide-notes" />
        </label>
      </aside>
    </div>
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
  align-items: center;
  gap: 14px;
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
.se-layouts {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
</style>
