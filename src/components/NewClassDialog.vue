<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import type { ClassTemplate, Module } from '@shared/types'
import { formatMinutes } from '@shared/time'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import Modal from './Modal.vue'
import DurationPicker from './DurationPicker.vue'

const props = defineProps<{ moduleId?: string | null }>()
const emit = defineEmits<{ close: []; created: [id: string] }>()
const ui = useUi()

const title = ref('')
const modules = ref<Module[]>([])
const moduleId = ref<string | null>(props.moduleId ?? null)
const newModule = ref('')
const templates = ref<ClassTemplate[]>([])
const templateId = ref('builtin:90')
const minutes = ref(90)
/** El profesor eligió la duración: elegir otra plantilla ya no la cambia. */
const durationTouched = ref(false)
const busy = ref(false)

onMounted(async () => {
  modules.value = (await ui.attempt(() => api.modules.list())) ?? []
  templates.value = (await ui.attempt(() => api.classes.templates())) ?? []
  if (!moduleId.value && modules.value.length) moduleId.value = modules.value[0].id
})

const template = computed(() => templates.value.find((t) => t.id === templateId.value))

function pickTemplate(t: ClassTemplate) {
  templateId.value = t.id
  if (!durationTouched.value) minutes.value = t.targetMinutes
}

async function create() {
  if (!title.value.trim()) return ui.toast('Escriba un nombre para la clase.', 'error')
  busy.value = true
  try {
    let mid = moduleId.value
    if (mid === '__new') {
      mid = (await api.modules.create(newModule.value)).id
    }
    const c = await api.classes.create({ moduleId: mid, title: title.value, targetMinutes: minutes.value, templateId: templateId.value })
    emit('created', c.id)
    emit('close')
  } catch (e) {
    ui.error(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal title="Nueva clase" wide @close="emit('close')">
    <label class="field">
      <span>Nombre de la clase</span>
      <input v-model="title" class="input" placeholder="Ej.: Señalización vial" autofocus data-testid="class-title" @keydown.enter="create" />
    </label>
    <div class="grid grid-2">
      <label class="field">
        <span>Módulo</span>
        <select v-model="moduleId" class="select" data-testid="class-module">
          <option :value="null">Sin módulo</option>
          <option v-for="m in modules" :key="m.id" :value="m.id">{{ m.name }}</option>
          <option value="__new">+ Nuevo módulo…</option>
        </select>
        <input v-if="moduleId === '__new'" v-model="newModule" class="input" placeholder="Nombre del módulo (ej.: Normas de tránsito)" />
      </label>
      <div class="field">
        <span>Duración</span>
        <DurationPicker :model-value="minutes" @update:model-value="(m) => ((minutes = m), (durationTouched = true))" />
      </div>
    </div>
    <div class="field">
      <span>Plantilla</span>
      <div class="grid grid-3">
        <button
          v-for="t in templates"
          :key="t.id"
          class="card"
          style="text-align: left; cursor: pointer"
          :style="t.id === templateId ? 'border-color: var(--blue); box-shadow: 0 0 0 2px var(--blue)' : ''"
          :data-testid="`template-${t.id}`"
          @click="pickTemplate(t)"
        >
          <strong>{{ t.name }}</strong>
          <p class="subtle">{{ t.blocks.length }} partes<span v-if="!t.builtin"> · plantilla propia</span></p>
          <p class="small muted" style="margin-top: 6px">{{ t.blocks.map((b) => b.title).join(' · ') }}</p>
        </button>
      </div>
      <p v-if="template && template.targetMinutes !== minutes" class="hint">
        Los minutos de cada parte se ajustarán a {{ formatMinutes(minutes) }}.
      </p>
    </div>
    <template #footer>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button class="btn btn-primary btn-lg" :disabled="busy" data-testid="create-class" @click="create">Crear clase</button>
    </template>
  </Modal>
</template>
