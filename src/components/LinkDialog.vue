<script setup lang="ts">
// Agregar un enlace (video o página web) o editar un material: su nombre y, si es
// un enlace, su dirección y cómo abrirlo. Qué es cada dirección lo dice el núcleo
// (`links.inspect`): aquí no se adivina nada.
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import type { LinkInfo, LinkMode, Resource } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useClassroom } from '@/stores/classroom'
import { linkHint, linkIntro, linkIsVideo, linkModes } from '@/lib/linkTexts'
import Modal from './Modal.vue'

/** `edit`: el material que se edita. Sin él, se agrega un enlace nuevo. */
const props = defineProps<{ edit?: Resource | null }>()
const emit = defineEmits<{ close: []; saved: [resource: Resource, created: boolean] }>()
const ui = useUi()
const cr = useClassroom()

const isLink = computed(() => !props.edit || props.edit.kind === 'link')
const savedMode: LinkMode = props.edit?.linkOpts?.mode ?? 'auto'
const title = ref(props.edit?.title ?? '')
const url = ref(props.edit?.url ?? '')
const mode = ref<LinkMode>(savedMode)
const info = ref<LinkInfo | null>(null)
const busy = ref(false)

const heading = computed(() => (!props.edit ? 'Agregar enlace en línea' : isLink.value ? 'Editar enlace' : 'Cambiar nombre'))
const browserOn = computed(() => !!cr.view?.browserCaps)

// La pista se pide al núcleo tras una pausa corta; solo cuenta la última respuesta.
let timer: number | undefined
let asked = 0
function inspect() {
  window.clearTimeout(timer)
  const text = url.value.trim()
  if (!isLink.value || !text) {
    asked++
    info.value = null
    return
  }
  timer = window.setTimeout(async () => {
    const mine = ++asked
    const r = await api.links.inspect(text, mode.value).catch(() => null)
    if (mine === asked) info.value = r
  }, 150)
}
watch([url, mode], inspect, { immediate: true })
onBeforeUnmount(() => window.clearTimeout(timer))

async function save() {
  if (busy.value) return
  busy.value = true
  try {
    const edit = props.edit
    if (!edit) {
      const r = await ui.attempt(() => api.resources.addLink(title.value, url.value))
      if (r) emit('saved', r, true)
      return
    }
    const changes = isLink.value
      ? { title: title.value, url: url.value, ...(mode.value !== savedMode ? { linkOpts: { mode: mode.value, variant: null } } : {}) }
      : { title: title.value }
    const r = await ui.attempt(() => api.resources.update(edit.id, changes))
    if (r) emit('saved', r, false)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal :title="heading" @close="emit('close')">
    <p v-if="!edit" class="small muted" data-testid="link-intro">{{ linkIntro(browserOn) }}</p>
    <p v-else-if="isLink" class="small muted">Corrija el nombre o pegue otra dirección. Las clases que usan este enlace tomarán los cambios solas.</p>
    <template v-if="isLink">
      <label class="field">
        <span>Dirección (https://…)</span>
        <input v-model="url" class="input" placeholder="https://www.youtube.com/watch?v=…" data-testid="link-url" />
      </label>
      <p v-if="info" class="notice small" :class="{ 'notice-ok': info.target !== 'external' }" :data-testid="linkIsVideo(info) ? 'link-is-video' : 'link-is-page'">
        {{ linkHint(info) }}
      </p>
      <label v-if="edit" class="field">
        <span>Cómo abrirlo</span>
        <select v-model="mode" class="select" data-testid="link-mode">
          <option v-for="m in linkModes" :key="m.value" :value="m.value">{{ m.label }}</option>
        </select>
      </label>
    </template>
    <label class="field">
      <span>Nombre</span>
      <input v-model="title" class="input" placeholder="Ej.: Video sobre glorietas" data-testid="link-title" @keydown.enter="save" />
    </label>
    <template #footer>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button class="btn btn-primary" :disabled="busy" data-testid="link-save" @click="save">{{ edit ? 'Guardar' : 'Agregar' }}</button>
    </template>
  </Modal>
</template>
