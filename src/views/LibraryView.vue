<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { ExternalLink, FolderOpen, LayoutPanelTop, Link, Pencil, Tags, Trash2, Upload } from 'lucide-vue-next'
import type { Resource, ResourceKind, TagCount } from '@shared/types'
import { formatBytes, formatDate, formatDuration } from '@shared/format'
import { platform } from '@shared/platform'
import AudienceStage from '@shared/components/AudienceStage.vue'
import { api } from '@/services/api'
import { linkVideoLabel, linkVideoProvider } from '@/lib/onlineVideo'
import { useUi } from '@/stores/ui'
import { useImport } from '@/composables/useImport'
import { useDropTarget } from '@/composables/useDrop'
import { resourceKinds } from '@/texts/es'
import Modal from '@/components/Modal.vue'
import ResourceThumb from '@/components/ResourceThumb.vue'
import TagInput from '@/components/TagInput.vue'

const ui = useUi()
const router = useRouter()
const { importPaths, pickAndImport } = useImport()
const items = ref<Resource[]>([])
const kind = ref<ResourceKind | null>(null)
const search = ref('')
/** Tema elegido para filtrar (y que se pone solo a lo que se agrega mientras está elegido). */
const tag = ref<string | null>(null)
const tags = ref<TagCount[]>([])
const tagsFor = ref<Resource | null>(null)
const tagsDraft = ref<string[]>([])
/** Agregar un enlace (sin `id`) o editar un material: nombre y, si es enlace, su dirección. */
const linkDialog = ref<{ id?: string; kind: ResourceKind; title: string; url: string } | null>(null)
const preview = ref<{ r: Resource; page: number; count: number } | null>(null)

async function load() {
  items.value = (await ui.attempt(() => api.resources.list({ kind: kind.value, search: search.value || null, tag: tag.value }))) ?? []
  tags.value = (await ui.attempt(() => api.resources.tags())) ?? []
}
onMounted(load)
watch([kind, tag], load)

/** Con un tema elegido, lo que se agrega queda en ese tema. */
async function tagNew(added: Resource[]) {
  const t = tag.value
  if (!t || !added.length) return
  for (const r of added) await ui.attempt(() => api.resources.setTags(r.id, [...r.tags, t]))
  ui.toast(`${added.length === 1 ? 'Quedó' : 'Quedaron'} en el tema «${t}».`, 'ok')
}

function editTags(r: Resource) {
  tagsFor.value = r
  tagsDraft.value = [...r.tags]
}
async function saveTags() {
  const r = tagsFor.value
  if (!r) return
  if (await ui.attempt(() => api.resources.setTags(r.id, tagsDraft.value))) {
    tagsFor.value = null
    await load()
  }
}
let t: number | undefined
watch(search, () => {
  window.clearTimeout(t)
  t = window.setTimeout(load, 200)
})

useDropTarget(
  async (paths) => {
    await tagNew(await importPaths(paths))
    await load()
  },
  () => 'Suelte para agregar a Materiales',
)

async function add() {
  await tagNew(await pickAndImport())
  await load()
}

async function addLink() {
  const d = linkDialog.value
  if (!d) return
  if (d.id) {
    const id = d.id
    const changes = d.kind === 'link' ? { title: d.title, url: d.url } : { title: d.title }
    if (await ui.attempt(() => api.resources.update(id, changes))) {
      linkDialog.value = null
      ui.toast('Cambios guardados.', 'ok')
      await load()
    }
    return
  }
  const r = await ui.attempt(() => api.resources.addLink(d.title, d.url))
  if (r) {
    linkDialog.value = null
    await tagNew([r])
    await load()
  }
}

function rename(r: Resource) {
  linkDialog.value = { id: r.id, kind: r.kind, title: r.title, url: r.url ?? '' }
}

async function remove(r: Resource) {
  if ((await ui.attempt(() => api.resources.remove(r.id))) === undefined) return
  await load()
  ui.toast(
    r.usageCount ? `«${r.title}» enviado a la papelera (se usaba en ${r.usageCount} ${r.usageCount === 1 ? 'clase' : 'clases'}).` : `«${r.title}» enviado a la papelera.`,
    'info',
    { label: 'Deshacer', run: async () => { await api.trash.restore('resources', r.id); await load() } },
  )
}

async function createSlides() {
  const r = await ui.attempt(() => api.slides.create('Nueva presentación'))
  if (!r) return
  await tagNew([r])
  router.push(`/diapositivas/${r.id}`)
}

function open(r: Resource) {
  if (r.kind === 'slides') return void router.push(`/diapositivas/${r.id}`)
  if (r.kind === 'link' && r.url) platform.openExternal(r.url)
  else preview.value = { r, page: 1, count: r.pageCount ?? 1 }
}

function previewView(p: { r: Resource; page: number }) {
  const r = p.r
  const stage =
    r.kind === 'pdf'
      ? { type: 'pdf' as const, resourceId: r.id, page: p.page }
      : r.kind === 'image'
        ? { type: 'image' as const, resourceId: r.id }
        : { type: 'video' as const, resourceId: r.id, playing: false, positionS: 0, atMs: Date.now(), volume: 1 }
  return { revision: 1, stage }
}
</script>

<template>
  <div class="page" data-testid="library">
    <div class="page-head">
      <div>
        <h1>Materiales</h1>
        <p class="page-sub">Presentaciones (PowerPoint o PDF), diapositivas propias, videos MP4, imágenes y enlaces. Se guardan en este equipo y funcionan sin Internet.</p>
      </div>
      <span class="spacer" />
      <button class="btn btn-lg" @click="linkDialog = { kind: 'link', title: '', url: '' }"><Link :size="20" /> Agregar enlace</button>
      <button class="btn btn-lg" data-testid="library-create-slides" @click="createSlides"><LayoutPanelTop :size="20" /> Crear diapositivas</button>
      <button class="btn btn-primary btn-lg" data-testid="library-add" @click="add"><Upload :size="20" /> Agregar archivos</button>
    </div>
    <div class="row">
      <div class="chips">
        <button class="chip" :aria-pressed="kind === null" @click="kind = null">Todos</button>
        <button v-for="(label, k) in resourceKinds" :key="k" class="chip" :aria-pressed="kind === k" @click="kind = k">{{ label }}</button>
      </div>
      <span class="spacer" />
      <input v-model="search" class="input" style="max-width: 320px" placeholder="Buscar por nombre o tema…" aria-label="Buscar materiales" />
    </div>
    <div v-if="tags.length" class="row" style="flex-wrap: wrap; gap: 8px" data-testid="tag-filter">
      <span class="subtle"><Tags :size="16" style="vertical-align: -3px" /> Temas:</span>
      <button class="chip" :aria-pressed="tag === null" @click="tag = null">Todos los temas</button>
      <button v-for="t in tags" :key="t.tag" class="chip" :aria-pressed="tag === t.tag" :data-testid="`tag-filter-${t.tag}`" @click="tag = tag === t.tag ? null : t.tag">
        {{ t.tag }} <span class="tag-count">({{ t.count }})</span>
      </button>
    </div>
    <p v-if="tag" class="hint">Lo que agregue ahora quedará en el tema «{{ tag }}».</p>

    <div v-if="!items.length && (tag || search)" class="card empty">
      <Tags :size="40" />
      <h3>No hay materiales {{ tag ? `en el tema «${tag}»` : 'con esa búsqueda' }}</h3>
      <p>Agregue uno aquí (quedará en este tema) o use «Poner tema» en cada material.</p>
    </div>
    <div v-else-if="!items.length" class="card empty">
      <FolderOpen :size="40" />
      <h3>Todavía no hay materiales</h3>
      <p>Arrastre aquí sus PowerPoint, PDF, videos MP4 o imágenes desde el Explorador de Windows, o use «Agregar archivos».</p>
      <p class="small">Los PowerPoint se convierten solos si el equipo tiene PowerPoint o LibreOffice. También puede «Crear diapositivas» aquí mismo.</p>
    </div>

    <div class="grid grid-auto">
      <div v-for="r in items" :key="r.id" class="card col" style="gap: 8px; padding: 12px" :data-testid="`resource-${r.title}`">
        <button style="border: 0; padding: 0; background: none; cursor: pointer" :aria-label="`Ver ${r.title}`" @click="open(r)">
          <ResourceThumb :resource="r" />
        </button>
        <strong class="ellipsis" :title="r.title">{{ r.title }}</strong>
        <div class="row subtle" style="gap: 6px">
          <span>{{ resourceKinds[r.kind] }}</span>
          <span v-if="r.pageCount">· {{ r.pageCount }} {{ r.kind === 'slides' ? 'diap.' : 'págs.' }}</span>
          <span v-if="r.originalName && /\.(pptx?|ppsx?|odp)$/i.test(r.originalName)" class="badge">Desde PowerPoint</span>
          <span v-if="r.durationS">· {{ formatDuration(r.durationS) }}</span>
          <span v-if="r.sizeBytes">· {{ formatBytes(r.sizeBytes) }}</span>
        </div>
        <div class="row" style="gap: 6px">
          <span v-if="r.status === 'missing'" class="badge badge-danger">Falta el archivo</span>
          <span v-else-if="r.status === 'unplayable'" class="badge badge-danger">No se puede reproducir</span>
          <span v-else-if="r.kind === 'link' && linkVideoProvider(r.url)" class="badge badge-blue">{{ linkVideoLabel[linkVideoProvider(r.url)!] }} · se ve en la app</span>
          <span v-if="r.kind === 'link'" class="badge badge-warn">Necesita Internet</span>
          <span v-else class="badge badge-ok">Sin conexión ✓</span>
          <span class="badge">{{ r.usageCount ? `En ${r.usageCount} ${r.usageCount === 1 ? 'clase' : 'clases'}` : 'Sin usar' }}</span>
        </div>
        <div class="row" style="gap: 6px; flex-wrap: wrap">
          <span v-if="r.tags.length" class="row" style="gap: 6px; flex-wrap: wrap" data-testid="card-tags">
            <button v-for="t in r.tags" :key="t" class="badge badge-blue tag-badge" :title="`Ver el tema «${t}»`" @click="tag = t">{{ t }}</button>
          </span>
          <button class="tag-edit" data-testid="card-tags-edit" :aria-label="`Temas de ${r.title}`" @click="editTags(r)">
            <Tags :size="14" /> {{ r.tags.length ? 'Cambiar' : 'Poner tema' }}
          </button>
        </div>
        <div class="row" style="gap: 4px">
          <span class="subtle small spacer">{{ formatDate(r.importedAt) }}</span>
          <button v-if="r.kind === 'link'" class="btn btn-ghost btn-icon btn-sm" aria-label="Abrir enlace" @click="open(r)"><ExternalLink :size="16" /></button>
          <button v-if="r.kind === 'slides'" class="btn btn-sm" @click="open(r)">Editar</button>
          <button
            v-else
            class="btn btn-ghost btn-icon btn-sm"
            :aria-label="r.kind === 'link' ? 'Editar enlace' : 'Cambiar nombre'"
            :title="r.kind === 'link' ? 'Editar el nombre o la dirección' : 'Cambiar el nombre'"
            data-testid="card-edit"
            @click="rename(r)"
          >
            <Pencil :size="16" />
          </button>
          <button class="btn btn-ghost btn-icon btn-sm" aria-label="Eliminar" @click="remove(r)"><Trash2 :size="16" /></button>
        </div>
      </div>
    </div>

    <Modal v-if="tagsFor" :title="`Temas de «${tagsFor.title}»`" @close="tagsFor = null">
      <p class="small muted">Agrupe sus materiales por tema (por ejemplo, «Señales», «Técnica 1» o «Prioridad de paso») para encontrarlos rápido aquí y al armar una clase.</p>
      <TagInput v-model="tagsDraft" :suggestions="tags.map((t) => t.tag)" />
      <template #footer>
        <button class="btn" @click="tagsFor = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="tags-save" @click="saveTags">Guardar</button>
      </template>
    </Modal>

    <Modal
      v-if="linkDialog"
      :title="!linkDialog.id ? 'Agregar enlace en línea' : linkDialog.kind === 'link' ? 'Editar enlace' : 'Cambiar nombre'"
      @close="linkDialog = null"
    >
      <p v-if="!linkDialog.id" class="small muted">
        Los videos de <strong>YouTube</strong> y <strong>Vimeo</strong> (y los enlaces a archivos .mp4 o .webm) se ven dentro de Aula Digital, en el
        proyector, y se controlan desde Mi pantalla. Otras páginas se abren en el navegador. Todos necesitan Internet durante la clase; si
        tiene permiso para guardar el video, es más seguro descargarlo y agregarlo como archivo MP4.
      </p>
      <p v-else-if="linkDialog.kind === 'link'" class="small muted">
        Corrija el nombre o pegue otra dirección. Las clases que usan este enlace tomarán los cambios solas.
      </p>
      <template v-if="linkDialog.kind === 'link'">
        <label class="field"><span>Dirección (https://…)</span><input v-model="linkDialog.url" class="input" placeholder="https://www.youtube.com/watch?v=…" data-testid="link-url" /></label>
        <p v-if="linkVideoProvider(linkDialog.url)" class="notice notice-ok small" data-testid="link-is-video">
          {{ linkVideoLabel[linkVideoProvider(linkDialog.url)!] }}: se verá dentro de la aplicación.
        </p>
      </template>
      <label class="field">
        <span>Nombre</span>
        <input v-model="linkDialog.title" class="input" placeholder="Ej.: Video sobre glorietas" data-testid="link-title" @keydown.enter="addLink" />
      </label>
      <template #footer>
        <button class="btn" @click="linkDialog = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="link-save" @click="addLink">{{ linkDialog.id ? 'Guardar' : 'Agregar' }}</button>
      </template>
    </Modal>

    <Modal v-if="preview" :title="preview.r.title" wide @close="preview = null">
      <div style="aspect-ratio: 16/9; border-radius: 10px; overflow: hidden">
        <AudienceStage v-if="preview.r.kind !== 'video'" :view="previewView(preview)" />
        <video v-else :src="platform.resourceUrl(preview.r.id)" controls style="width: 100%; height: 100%; background: #000" />
      </div>
      <div v-if="preview.r.kind === 'pdf'" class="row">
        <button class="btn" :disabled="preview.page <= 1" @click="preview.page--">Anterior</button>
        <span class="spacer" style="text-align: center">Página {{ preview.page }} de {{ preview.r.pageCount ?? '?' }}</span>
        <button class="btn" :disabled="preview.page >= (preview.r.pageCount ?? 1)" @click="preview.page++">Siguiente</button>
      </div>
    </Modal>
  </div>
</template>

<style scoped>
.tag-count {
  opacity: 0.7;
  font-weight: 500;
}
.tag-edit {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: 1px dashed var(--border-strong);
  border-radius: 999px;
  background: none;
  color: var(--muted);
  font: inherit;
  font-size: 13px;
  font-weight: 600;
  padding: 2px 10px;
  cursor: pointer;
}
.tag-edit:hover {
  border-color: var(--blue);
  color: var(--blue);
}
.tag-badge {
  border: 0;
  cursor: pointer;
  font: inherit;
  font-size: 13px;
}
</style>
