<script setup lang="ts">
import { computed, ref } from 'vue'
import { CircleCheck, CircleX } from 'lucide-vue-next'
import type { Question } from '@shared/types'
import { optionLabel } from '@shared/format'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { parsePastedQuestions, type ParsedQuestion } from '@/lib/questionParser'
import Modal from './Modal.vue'

const props = defineProps<{ initial?: ParsedQuestion[]; title?: string }>()
const emit = defineEmits<{ close: []; created: [qs: Question[]] }>()
const ui = useUi()

const raw = ref('')
const category = ref('')
const busy = ref(false)
const example = `1. ¿Escriba aquí la primera pregunta?
a) Primera opción
*b) Opción correcta (marcada con asterisco)
c) Tercera opción
d) Cuarta opción
Explicación: texto opcional

2. ¿Segunda pregunta?
a) Sí
*b) No`

const parsed = computed<ParsedQuestion[]>(() => props.initial ?? parsePastedQuestions(raw.value, category.value))
const valid = computed(() => parsed.value.filter((q) => q.input))
const invalid = computed(() => parsed.value.filter((q) => !q.input))

async function create() {
  busy.value = true
  try {
    const inputs = valid.value.map((q) => ({ ...q.input!, category: q.input!.category || category.value }))
    const qs = await api.questions.createMany(inputs)
    ui.toast(`Se agregaron ${qs.length} preguntas.`, 'ok')
    emit('created', qs)
  } catch (e) {
    ui.error(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal :title="title ?? 'Pegar preguntas'" wide @close="emit('close')">
    <div class="grid grid-2" style="align-items: start">
      <div class="col">
        <template v-if="!initial">
          <p class="small muted">
            Copie sus preguntas desde Word y péguelas aquí. Marque la respuesta correcta con un asterisco (*). Separe las preguntas con una
            línea en blanco.
          </p>
          <textarea v-model="raw" class="textarea mono" rows="16" :placeholder="example" data-testid="paste-area" />
        </template>
        <label class="field">
          <span>Categoría para todas (opcional)</span>
          <input v-model="category" class="input" placeholder="Ej.: Señales de tránsito" />
        </label>
      </div>
      <div class="col">
        <div class="row">
          <span class="badge badge-ok">{{ valid.length }} listas</span>
          <span v-if="invalid.length" class="badge badge-danger">{{ invalid.length }} con errores</span>
        </div>
        <div class="list" style="max-height: 52vh; overflow: auto" data-testid="paste-preview">
          <div v-for="q in parsed" :key="q.index" class="list-item" style="align-items: flex-start">
            <CircleCheck v-if="q.input" :size="20" color="var(--ok)" />
            <CircleX v-else :size="20" color="var(--danger)" />
            <div class="spacer">
              <strong>{{ q.index }}. {{ q.text || '(sin texto)' }}</strong>
              <ol style="margin: 4px 0 0; padding-left: 0; list-style: none" class="small">
                <li v-for="(o, i) in q.options" :key="i" :style="{ fontWeight: o.correct ? 700 : 400, color: o.correct ? 'var(--ok)' : undefined }">
                  {{ optionLabel(i) }}) {{ o.text }} <span v-if="o.correct">✔</span>
                </li>
              </ol>
              <p v-for="e in q.errors" :key="e" class="small" style="color: var(--danger)">{{ e }}</p>
            </div>
          </div>
          <p v-if="!parsed.length" class="subtle">La vista previa aparecerá aquí.</p>
        </div>
      </div>
    </div>
    <template #footer>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button class="btn btn-primary btn-lg" :disabled="!valid.length || busy" data-testid="paste-create" @click="create">
        Agregar {{ valid.length }} preguntas
      </button>
    </template>
  </Modal>
</template>
