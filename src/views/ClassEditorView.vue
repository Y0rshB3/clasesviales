<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Copy,
  FileText,
  Image,
  LayoutPanelTop,
  LayoutTemplate,
  Link,
  ListChecks,
  Minus,
  NotebookPen,
  Play,
  Plus,
  Presentation,
  Scale,
  Trash2,
  Upload,
  Video,
} from 'lucide-vue-next'
import type { Block, BlockItem, BlockKind, ClassDetail, ItemType, Module } from '@shared/types'
import { formatDuration } from '@shared/format'
import { formatMinutes } from '@shared/time'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { useDropTarget } from '@/composables/useDrop'
import { blockKinds } from '@/texts/es'
import TimeBar from '@/components/TimeBar.vue'
import ContentPicker from '@/components/ContentPicker.vue'
import StartClassDialog from '@/components/StartClassDialog.vue'

const props = defineProps<{ id: string }>()
const router = useRouter()
const ui = useUi()
const { importPaths, pickAndImport } = useImport()

const detail = ref<ClassDetail | null>(null)
const modules = ref<Module[]>([])
const selectedBlock = ref<string | null>(null)
const picker = ref<{ block: Block; tab: ItemType } | null>(null)
const openNotes = ref<Record<string, boolean>>({})
const start = ref<null | 'start' | 'rehearse'>(null)
const custom = ref(false)

async function load() {
  detail.value = (await ui.attempt(() => api.classes.get(props.id))) ?? null
  modules.value = (await ui.attempt(() => api.modules.list())) ?? []
  if (detail.value && !selectedBlock.value) {
    const firstContent = detail.value.blocks.find((b) => b.kind === 'content') ?? detail.value.blocks[0]
    selectedBlock.value = firstContent?.id ?? null
  }
  if (detail.value) custom.value = ![60, 75, 90].includes(detail.value.targetMinutes)
}
onMounted(load)

const target = computed(() => detail.value?.blocks.find((b) => b.id === selectedBlock.value) ?? detail.value?.blocks[0] ?? null)

const { refreshHint } = useDropTarget(
  async (paths) => {
    const block = target.value
    const added = await importPaths(paths, null, { quiet: !!block })
    if (block && added.length) await addItems(block, 'resource', added.map((r) => r.id))
  },
  () => (target.value ? `Suelte para agregar a «${target.value.title}»` : 'Suelte para agregar a la biblioteca'),
)

function select(b: Block) {
  selectedBlock.value = b.id
  refreshHint()
}

/** Ejecuta un cambio y reemplaza la clase con la versión que devuelve el núcleo. */
async function apply(fn: () => Promise<ClassDetail>) {
  const r = await ui.attempt(fn)
  if (r) detail.value = r
  return r
}

/** Cambio con "Deshacer". */
async function withUndo(label: string, fn: () => Promise<ClassDetail>) {
  if (!detail.value) return
  const snapshot = JSON.parse(JSON.stringify(detail.value)) as ClassDetail
  if (await apply(fn)) {
    ui.toast(label, 'info', { label: 'Deshacer', run: () => void apply(() => api.classes.restoreStructure(snapshot)) })
  }
}

const updateClass = (patch: Parameters<typeof api.classes.update>[1]) => apply(() => api.classes.update(props.id, patch))
const updateBlock = (b: Block, patch: Parameters<typeof api.blocks.update>[1]) => apply(() => api.blocks.update(b.id, patch))

let notesTimer: number | undefined
function debounced(fn: () => void) {
  window.clearTimeout(notesTimer)
  notesTimer = window.setTimeout(fn, 600)
}

function setMinutes(b: Block, delta: number) {
  const m = Math.max(1, b.plannedMinutes + delta)
  b.plannedMinutes = m
  updateBlock(b, { plannedMinutes: m })
}

async function addItems(block: Block, type: ItemType, ids: string[]) {
  for (const id of ids) {
    await apply(() => api.items.add({ blockId: block.id, itemType: type, refId: id, position: null }))
  }
  picker.value = null
  if (ids.length) ui.toast(`${ids.length === 1 ? 'Se agregó 1 elemento' : `Se agregaron ${ids.length} elementos`} a «${block.title}».`, 'ok')
}

async function addBlock(kind: BlockKind) {
  if (!detail.value) return
  const minutes = kind === 'break' ? 5 : kind === 'closing' ? 5 : kind === 'quiz' ? 15 : 15
  const r = await apply(() => api.blocks.add({ classId: props.id, title: blockKinds[kind], kind, plannedMinutes: minutes, position: null }))
  if (r) select(r.blocks[r.blocks.length - 1])
}

function itemIcon(it: BlockItem) {
  if (it.question) return ListChecks
  if (it.article) return Scale
  return { pdf: Presentation, video: Video, image: Image, link: Link, slides: LayoutPanelTop }[it.resource!.kind]
}

function itemTitle(it: BlockItem): string {
  return it.resource?.title ?? it.question?.text ?? (it.article ? `${it.article.number ? `Art. ${it.article.number} · ` : ''}${it.article.title}` : '')
}

function itemMeta(it: BlockItem): string {
  if (it.resource?.kind === 'pdf') return it.resource.pageCount ? `${it.resource.pageCount} páginas` : 'Presentación'
  if (it.resource?.kind === 'video') return it.resource.durationS ? `Video · ${formatDuration(it.resource.durationS)}` : 'Video'
  if (it.resource?.kind === 'image') return 'Imagen'
  if (it.resource?.kind === 'link') return 'Enlace en línea · necesita Internet'
  if (it.resource?.kind === 'slides') return `Diapositivas · ${it.resource.pageCount ?? 0}`
  if (it.question) {
    const c = it.question.options.findIndex((o) => o.isCorrect)
    return it.question.kind === 'poll' ? 'Encuesta' : `Pregunta · correcta: ${c >= 0 ? String.fromCharCode(65 + c) : '—'}`
  }
  if (it.article) return it.article.sourceName
  return ''
}

/** Minutos sugeridos por el contenido (orientativo). */
function suggested(b: Block): number | null {
  let s = 0
  for (const it of b.items) {
    if (it.resource?.kind === 'video' && it.resource.durationS) s += it.resource.durationS / 60 + 1
    if (it.question) s += 1.5
  }
  return s > 0 ? Math.ceil(s) : null
}

/** Crea una presentación propia en la parte y abre el editor. */
async function createSlides(b: Block) {
  const r = await ui.attempt(() => api.slides.create(b.kind === 'content' || b.kind === 'closing' ? `${detail.value?.title ?? ''} · ${b.title}` : b.title))
  if (!r) return
  await apply(() => api.items.add({ blockId: b.id, itemType: 'resource', refId: r.id, position: null }))
  router.push(`/diapositivas/${r.id}?volver=/clases/${props.id}`)
}

function editSlides(it: BlockItem) {
  if (it.resource) router.push(`/diapositivas/${it.resource.id}?volver=/clases/${props.id}`)
}

async function quickImport() {
  const block = target.value
  const added = await pickAndImport(null, { quiet: !!block })
  if (block && added.length) await addItems(block, 'resource', added.map((x) => x.id))
}

async function moveItem(b: Block, it: BlockItem, delta: number) {
  const pos = it.position + delta
  if (pos < 0 || pos >= b.items.length) return
  await apply(() => api.items.move(it.id, b.id, pos))
}

async function setPages(it: BlockItem, from: string, to: string) {
  const f = from ? Number(from) : null
  const t = to ? Number(to) : null
  await apply(() => api.items.setPages(it.id, f, t))
}

async function duplicate(asTemplate: boolean) {
  const r = await ui.attempt(() => api.classes.duplicate(props.id, asTemplate))
  if (!r) return
  if (asTemplate) ui.toast('Guardada como plantilla: aparecerá al crear una clase nueva.', 'ok')
  else router.push(`/clases/${r.id}`)
}
</script>

<template>
  <div v-if="detail" class="page" data-testid="class-editor">
    <div class="row">
      <RouterLink to="/clases" class="btn btn-ghost btn-sm"><ArrowLeft :size="18" /> Mis clases</RouterLink>
      <span class="spacer" />
      <span class="subtle">Los cambios se guardan solos</span>
    </div>

    <div class="page-head" style="align-items: flex-start">
      <div class="spacer col" style="gap: 8px">
        <input
          class="input input-title"
          :value="detail.title"
          aria-label="Nombre de la clase"
          data-testid="editor-title"
          @change="updateClass({ title: ($event.target as HTMLInputElement).value })"
        />
        <div class="row">
          <select
            class="select"
            style="width: auto"
            :value="detail.moduleId ?? ''"
            aria-label="Módulo"
            @change="
              (($event.target as HTMLSelectElement).value
                ? updateClass({ moduleId: ($event.target as HTMLSelectElement).value })
                : updateClass({ clearModule: true }))
            "
          >
            <option value="">Sin módulo</option>
            <option v-for="m in modules" :key="m.id" :value="m.id">{{ m.name }}</option>
          </select>
          <div class="chips">
            <button
              v-for="m in [60, 75, 90]"
              :key="m"
              class="chip"
              :aria-pressed="!custom && detail.targetMinutes === m"
              @click="custom = false; updateClass({ targetMinutes: m })"
            >
              {{ formatMinutes(m) }}
            </button>
            <button class="chip" :aria-pressed="custom" @click="custom = true">Otra</button>
            <input
              v-if="custom"
              type="number"
              class="input"
              style="width: 100px"
              min="10"
              :value="detail.targetMinutes"
              aria-label="Duración en minutos"
              @change="updateClass({ targetMinutes: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>
        </div>
      </div>
      <div class="row">
        <button class="btn" title="Duplicar" @click="duplicate(false)"><Copy :size="18" /> Duplicar</button>
        <button class="btn" title="Guardar como plantilla" @click="duplicate(true)"><LayoutTemplate :size="18" /> Plantilla</button>
        <button class="btn btn-lg" data-testid="rehearse" @click="start = 'rehearse'">Ensayar</button>
        <button class="btn btn-primary btn-lg" data-testid="editor-start" @click="start = 'start'"><Play :size="20" /> Iniciar clase</button>
      </div>
    </div>

    <TimeBar :blocks="detail.blocks" :target="detail.targetMinutes" class="card" />

    <div class="grid" style="grid-template-columns: minmax(0, 1fr) 320px; align-items: start">
      <div class="col" style="gap: 14px">
        <section
          v-for="(b, bi) in detail.blocks"
          :key="b.id"
          class="card"
          :style="b.id === target?.id ? 'border-color: var(--blue); box-shadow: 0 0 0 1px var(--blue)' : ''"
          :data-testid="`block-${bi}`"
          @click="select(b)"
        >
          <div class="row" style="gap: 8px">
            <span class="timebar-seg" :class="`k-${b.kind}`" style="width: 6px; height: 34px; border-radius: 4px" />
            <input
              class="input"
              style="font-weight: 650; flex: 1; min-width: 180px"
              :value="b.title"
              aria-label="Nombre de la parte"
              @change="updateBlock(b, { title: ($event.target as HTMLInputElement).value })"
            />
            <select class="select" style="width: auto" :value="b.kind" aria-label="Tipo de parte" @change="updateBlock(b, { kind: ($event.target as HTMLSelectElement).value as BlockKind })">
              <option v-for="(label, k) in blockKinds" :key="k" :value="k">{{ label }}</option>
            </select>
            <div class="row" style="gap: 4px" role="group" aria-label="Minutos">
              <button class="btn btn-icon" aria-label="Menos minutos" @click.stop="setMinutes(b, -5)"><Minus :size="18" /></button>
              <strong style="min-width: 64px; text-align: center" :data-testid="`minutes-${bi}`">{{ b.plannedMinutes }} min</strong>
              <button class="btn btn-icon" aria-label="Más minutos" @click.stop="setMinutes(b, 5)"><Plus :size="18" /></button>
            </div>
            <button class="btn btn-ghost btn-icon" aria-label="Subir parte" :disabled="bi === 0" @click.stop="apply(() => api.blocks.move(b.id, bi - 1))">
              <ArrowUp :size="18" />
            </button>
            <button
              class="btn btn-ghost btn-icon"
              aria-label="Bajar parte"
              :disabled="bi === detail.blocks.length - 1"
              @click.stop="apply(() => api.blocks.move(b.id, bi + 1))"
            >
              <ArrowDown :size="18" />
            </button>
            <button class="btn btn-ghost btn-icon" aria-label="Eliminar parte" @click.stop="withUndo(`Se eliminó «${b.title}».`, () => api.blocks.remove(b.id))">
              <Trash2 :size="18" />
            </button>
          </div>
          <p v-if="suggested(b) && suggested(b)! > b.plannedMinutes" class="hint" style="margin: 6px 0 0 14px; color: var(--warn)">
            El contenido de esta parte parece necesitar unos {{ suggested(b) }} min.
          </p>

          <div class="list" style="margin: 8px 0 0 14px">
            <div v-for="it in b.items" :key="it.id" class="list-item" :data-testid="`item-${bi}`">
              <component :is="itemIcon(it)" :size="20" color="var(--blue)" />
              <div class="spacer" style="min-width: 0">
                <div class="ellipsis"><strong>{{ itemTitle(it) }}</strong></div>
                <div class="row subtle" style="gap: 6px">
                  {{ itemMeta(it) }}
                  <span v-if="it.resource && it.resource.status !== 'ok'" class="badge badge-danger">
                    {{ it.resource.status === 'missing' ? 'Falta el archivo' : 'No se puede reproducir' }}
                  </span>
                  <template v-if="it.resource?.kind === 'pdf'">
                    · Páginas
                    <input
                      class="input"
                      style="width: 64px; min-height: 30px; padding: 2px 6px"
                      type="number"
                      min="1"
                      :placeholder="'1'"
                      :value="it.pageFrom ?? ''"
                      aria-label="Desde la página"
                      @change="setPages(it, ($event.target as HTMLInputElement).value, String(it.pageTo ?? ''))"
                    />
                    a
                    <input
                      class="input"
                      style="width: 64px; min-height: 30px; padding: 2px 6px"
                      type="number"
                      min="1"
                      :placeholder="String(it.resource.pageCount ?? '')"
                      :value="it.pageTo ?? ''"
                      aria-label="Hasta la página"
                      @change="setPages(it, String(it.pageFrom ?? ''), ($event.target as HTMLInputElement).value)"
                    />
                  </template>
                </div>
              </div>
              <button v-if="it.resource?.kind === 'slides'" class="btn btn-sm" data-testid="edit-slides" @click.stop="editSlides(it)">Editar</button>
              <button class="btn btn-ghost btn-icon btn-sm" aria-label="Subir" :disabled="it.position === 0" @click.stop="moveItem(b, it, -1)"><ArrowUp :size="16" /></button>
              <button class="btn btn-ghost btn-icon btn-sm" aria-label="Bajar" :disabled="it.position === b.items.length - 1" @click.stop="moveItem(b, it, 1)">
                <ArrowDown :size="16" />
              </button>
              <button class="btn btn-ghost btn-icon btn-sm" aria-label="Quitar de la clase" @click.stop="withUndo('Se quitó de la clase.', () => api.items.remove(it.id))">
                <Trash2 :size="16" />
              </button>
            </div>
          </div>

          <div class="row" style="margin: 10px 0 0 14px">
            <button class="btn btn-sm" data-testid="add-material" @click.stop="select(b); picker = { block: b, tab: 'resource' }"><Upload :size="16" /> Material</button>
            <button class="btn btn-sm" data-testid="add-question" @click.stop="select(b); picker = { block: b, tab: 'question' }"><ListChecks :size="16" /> Pregunta</button>
            <button class="btn btn-sm" @click.stop="select(b); picker = { block: b, tab: 'article' }"><Scale :size="16" /> Artículo</button>
            <button class="btn btn-sm" data-testid="create-slides" @click.stop="createSlides(b)"><LayoutPanelTop :size="16" /> Diapositivas</button>
            <span v-if="!b.items.length && b.kind !== 'break'" class="subtle">o suelte aquí sus archivos</span>
            <span v-if="!b.items.length && b.kind === 'break'" class="subtle">Durante la pausa, el proyector muestra una cuenta regresiva.</span>
            <span class="spacer" />
            <button class="btn btn-sm btn-ghost" @click.stop="openNotes[b.id] = !openNotes[b.id]">
              <NotebookPen :size="16" /> Notas privadas<span v-if="b.notes" class="badge badge-blue">1</span>
            </button>
          </div>
          <textarea
            v-if="openNotes[b.id] || b.notes"
            class="textarea"
            style="margin: 10px 0 0 14px; width: calc(100% - 14px)"
            :value="b.notes"
            placeholder="Solo usted verá estas notas durante la clase."
            :data-testid="`notes-${bi}`"
            @click.stop
            @input="debounced(() => updateBlock(b, { notes: ($event.target as HTMLTextAreaElement).value }))"
          />
        </section>

        <div class="card row">
          <strong>Agregar parte:</strong>
          <button v-for="k in (['content', 'video', 'quiz', 'break', 'closing'] as BlockKind[])" :key="k" class="btn btn-sm" @click="addBlock(k)">
            <Plus :size="16" /> {{ blockKinds[k] }}
          </button>
        </div>
      </div>

      <aside class="col" style="position: sticky; top: 16px">
        <div class="card col">
          <h3>Agregar rápido</h3>
          <p class="small muted">Se agregarán a la parte seleccionada: <strong>{{ target?.title ?? '—' }}</strong></p>
          <button class="btn btn-primary" data-testid="quick-import" @click="quickImport">
            <Upload :size="18" /> Agregar archivos
          </button>
          <p class="hint">También puede arrastrar PowerPoint, PDF, videos MP4 e imágenes desde el Explorador de Windows.</p>
        </div>
        <div class="card col">
          <h3><NotebookPen :size="18" /> Notas de la clase</h3>
          <textarea
            class="textarea"
            rows="6"
            :value="detail.notes"
            placeholder="Recordatorios para usted. Nunca se muestran a los alumnos."
            @input="debounced(() => updateClass({ notes: ($event.target as HTMLTextAreaElement).value }))"
          />
        </div>
        <div class="card col small muted">
          <h3 style="color: var(--text)"><FileText :size="18" /> Consejo</h3>
          <p>¿Tiene un PowerPoint? Agréguelo directamente: se convierte solo (con PowerPoint o LibreOffice instalados).</p>
          <p>¿Quiere armar algo rápido? Use <strong>Diapositivas</strong> en cualquier parte de la clase.</p>
          <p>Puede usar la misma presentación en dos partes indicando las páginas (por ejemplo, 1 a 12 y 13 a 24).</p>
        </div>
      </aside>
    </div>

    <ContentPicker
      v-if="picker"
      :initial-tab="picker.tab"
      :block-title="picker.block.title"
      @close="picker = null"
      @add="(type, ids) => addItems(picker!.block, type, ids)"
    />
    <StartClassDialog v-if="start" :class-id="detail.id" :rehearsal="start === 'rehearse'" @close="start = null" />
  </div>
</template>
