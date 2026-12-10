<script setup lang="ts">
// «Usar en una clase»: el profesor consulta el manual como un diccionario y, con un tema
// completo o con una sola sección, dice en cuál clase y en qué parte la quiere.
import { computed, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import type { Block, ClassSummary, LegalArticle } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { blockKinds } from '@/texts/es'
import { defaultBlock, entriesLabel, pagesLabel } from '@/lib/dictionary'
import Modal from './Modal.vue'

const props = defineProps<{ title: string; articles: LegalArticle[] }>()
const emit = defineEmits<{ close: [] }>()
const ui = useUi()
const router = useRouter()

const NEW = '__new'
const classes = ref<ClassSummary[]>([])
const classId = ref('')
const blocks = ref<Block[]>([])
const blockId = ref('')
const newTitle = ref(props.title.slice(0, 120))
const busy = ref(false)
const ready = ref(false)

const sourceName = computed(() => props.articles[0]?.sourceName ?? '')
/** «6 secciones · págs. 40 a 52 de «Manual…»»: qué entra y de dónde sale. */
const what = computed(() => {
  const pages = pagesLabel(props.articles)
  return [entriesLabel(props.articles), pages ? `${pages} de «${sourceName.value}»` : `de «${sourceName.value}»`].join(' · ')
})

onMounted(async () => {
  const list = (await ui.attempt(() => api.classes.list())) ?? []
  // Primero la clase que el profesor tocó por última vez.
  classes.value = list.filter((c) => !c.isTemplate).sort((a, b) => (b.lastOpenedAt ?? b.updatedAt) - (a.lastOpenedAt ?? a.updatedAt))
  classId.value = classes.value[0]?.id ?? NEW
  ready.value = true
})

watch(classId, async (id) => {
  blocks.value = []
  blockId.value = ''
  if (!id || id === NEW) return
  const detail = await ui.attempt(() => api.classes.get(id))
  if (!detail || classId.value !== id) return
  blocks.value = detail.blocks
  blockId.value = defaultBlock(detail.blocks)?.id ?? ''
})

const block = computed(() => blocks.value.find((b) => b.id === blockId.value))
/** Las que ya están en esa parte no se repiten. */
const already = computed(() => {
  const there = new Set(block.value?.items.map((i) => i.article?.id).filter(Boolean))
  return props.articles.filter((a) => there.has(a.id)).length
})
const toAdd = computed(() => {
  const there = new Set(block.value?.items.map((i) => i.article?.id).filter(Boolean))
  return props.articles.filter((a) => !there.has(a.id))
})
const canAdd = computed(() => (classId.value === NEW ? !!newTitle.value.trim() : !!blockId.value && toAdd.value.length > 0))

async function add() {
  if (!canAdd.value || busy.value) return
  busy.value = true
  try {
    let id = classId.value
    let target = block.value
    if (id === NEW) {
      const modules = await api.modules.list()
      const created = await api.classes.create({ moduleId: modules[0]?.id ?? null, title: newTitle.value.trim(), targetMinutes: null, templateId: 'builtin:90' })
      id = created.id
      target = defaultBlock(created.blocks)
    }
    if (!target) throw new Error('La clase no tiene partes. Ábrala y agregue una.')
    const adding = toAdd.value
    const ids = adding.map((a) => a.id)
    const detail = await api.items.addMany(target.id, 'article', ids)
    const n = entriesLabel(adding)
    ui.toast(`${ids.length === 1 ? 'Se agregó' : 'Se agregaron'} ${n} a «${detail.title}», en «${target.title}».`, 'ok', { label: 'Abrir la clase', run: () => void router.push(`/clases/${id}`) }, 10000)
    emit('close')
  } catch (e) {
    ui.error(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal title="Usar en una clase" @close="emit('close')">
    <div class="use-what" data-testid="use-what">
      <strong>{{ title }}</strong>
      <span class="subtle">{{ what }}</span>
    </div>
    <template v-if="ready">
      <label class="field">
        <span>¿En cuál clase?</span>
        <select v-model="classId" class="input" data-testid="use-class">
          <option v-for="c in classes" :key="c.id" :value="c.id">{{ c.title }}</option>
          <option :value="NEW">Crear una clase nueva…</option>
        </select>
      </label>
      <template v-if="classId === NEW">
        <label class="field">
          <span>Nombre de la clase nueva</span>
          <input v-model="newTitle" class="input" maxlength="160" data-testid="use-new-title" />
        </label>
        <p class="hint">Se crea con las partes de una clase de 90 minutos; después puede cambiarlas.</p>
      </template>
      <label v-else class="field">
        <span>¿En qué parte de la clase?</span>
        <select v-model="blockId" class="input" data-testid="use-block">
          <option v-for="b in blocks" :key="b.id" :value="b.id">{{ b.title }} · {{ blockKinds[b.kind] }} · {{ b.plannedMinutes }} min</option>
        </select>
      </label>
      <p v-if="classId !== NEW && already" class="hint" data-testid="use-already">
        {{ already === articles.length ? 'Todo esto ya está en esa parte de la clase.' : `${already} ya ${already === 1 ? 'está' : 'están'} en esa parte: no se ${already === 1 ? 'repite' : 'repiten'}.` }}
      </p>
      <p class="hint">En clase, la pantalla de alumnos muestra el texto y dice de qué página del PDF sale.</p>
    </template>
    <template #footer>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button class="btn btn-primary btn-lg" :disabled="!canAdd || busy" data-testid="use-add" @click="add">
        {{ classId === NEW ? 'Crear la clase y agregar' : 'Agregar a la clase' }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.use-what {
  display: flex;
  flex-direction: column;
  gap: 2px;
  background: var(--blue-50);
  border-radius: var(--radius-sm);
  padding: 12px 14px;
  margin-bottom: 14px;
}
</style>
