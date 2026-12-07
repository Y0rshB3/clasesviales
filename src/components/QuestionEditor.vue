<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Plus, Trash2 } from 'lucide-vue-next'
import type { LegalArticle, Question, QuestionInput, QuestionKind, QuestionStatus } from '@shared/types'
import { optionLabel } from '@shared/format'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { questionKinds, questionStatuses } from '@/texts/es'
import Modal from './Modal.vue'
import { articleLabel } from '@shared/lawFormat'

const props = defineProps<{ question?: Question | null }>()
const emit = defineEmits<{ close: []; saved: [q: Question] }>()
const ui = useUi()

const q = props.question
const kind = ref<QuestionKind>(q?.kind ?? 'single')
const text = ref(q?.text ?? '')
const options = ref<{ text: string; isCorrect: boolean }[]>(
  q?.options.map((o) => ({ text: o.text, isCorrect: o.isCorrect })) ?? [
    { text: '', isCorrect: false },
    { text: '', isCorrect: false },
    { text: '', isCorrect: false },
    { text: '', isCorrect: false },
  ],
)
const explanation = ref(q?.explanation ?? '')
const category = ref(q?.category ?? '')
const difficulty = ref(q?.difficulty ?? '')
const status = ref<QuestionStatus>(q?.status ?? 'approved')
const articleIds = ref<string[]>(q?.articleIds ?? [])
const categories = ref<string[]>([])
const articles = ref<LegalArticle[]>([])
const busy = ref(false)

onMounted(async () => {
  categories.value = (await ui.attempt(() => api.questions.categories())) ?? []
  articles.value = (await ui.attempt(() => api.legal.articles())) ?? []
})

function setKind(k: QuestionKind) {
  kind.value = k
  if (k === 'true_false') options.value = [{ text: 'Verdadero', isCorrect: false }, { text: 'Falso', isCorrect: false }]
}
function markCorrect(i: number) {
  options.value.forEach((o, j) => (o.isCorrect = i === j))
}

const correctMissing = computed(() => kind.value !== 'poll' && !options.value.some((o) => o.isCorrect))

async function save() {
  busy.value = true
  const input: QuestionInput = {
    kind: kind.value,
    text: text.value,
    explanation: explanation.value,
    category: category.value,
    difficulty: difficulty.value,
    sourceNote: q?.sourceNote ?? '',
    status: status.value,
    origin: q?.origin ?? 'manual',
    options: options.value.filter((o) => o.text.trim()),
    articleIds: articleIds.value,
  }
  try {
    const saved = q ? await api.questions.update(q.id, input) : await api.questions.create(input)
    ui.toast('Pregunta guardada.', 'ok')
    emit('saved', saved)
  } catch (e) {
    ui.error(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal :title="q ? 'Editar pregunta' : 'Nueva pregunta'" wide @close="emit('close')">
    <div class="chips">
      <button v-for="(label, k) in questionKinds" :key="k" class="chip" :aria-pressed="kind === k" @click="setKind(k)">{{ label }}</button>
    </div>
    <label class="field">
      <span>Pregunta</span>
      <textarea v-model="text" class="textarea" rows="2" placeholder="Escriba la pregunta" data-testid="q-text" />
    </label>
    <div class="field">
      <span>Opciones <span v-if="kind !== 'poll'" class="hint">— marque la respuesta correcta</span></span>
      <div v-for="(o, i) in options" :key="i" class="row">
        <label v-if="kind !== 'poll'" class="check" :title="'Marcar como correcta'">
          <input type="radio" name="correct" :checked="o.isCorrect" :data-testid="`q-correct-${i}`" @change="markCorrect(i)" />
        </label>
        <span class="badge">{{ optionLabel(i) }}</span>
        <input v-model="o.text" class="input spacer" :placeholder="`Opción ${optionLabel(i)}`" :readonly="kind === 'true_false'" :data-testid="`q-opt-${i}`" />
        <button
          v-if="kind !== 'true_false' && options.length > 2"
          class="btn btn-ghost btn-icon"
          aria-label="Quitar opción"
          @click="options.splice(i, 1)"
        >
          <Trash2 :size="18" />
        </button>
      </div>
      <button v-if="kind !== 'true_false' && options.length < 6" class="btn btn-sm" style="justify-self: start" @click="options.push({ text: '', isCorrect: false })">
        <Plus :size="16" /> Opción
      </button>
      <p v-if="correctMissing" class="hint" style="color: var(--warn)">Falta marcar la respuesta correcta.</p>
    </div>
    <label class="field">
      <span>Explicación (se muestra al revelar la respuesta)</span>
      <textarea v-model="explanation" class="textarea" rows="2" />
    </label>
    <div class="grid grid-3">
      <label class="field">
        <span>Categoría</span>
        <input v-model="category" class="input" list="q-categories" placeholder="Ej.: Señales" />
        <datalist id="q-categories"><option v-for="c in categories" :key="c" :value="c" /></datalist>
      </label>
      <label class="field">
        <span>Dificultad</span>
        <select v-model="difficulty" class="select">
          <option value="">Sin indicar</option>
          <option value="fácil">Fácil</option>
          <option value="media">Media</option>
          <option value="difícil">Difícil</option>
        </select>
      </label>
      <label class="field">
        <span>Estado</span>
        <select v-model="status" class="select">
          <option v-for="(label, s) in questionStatuses" :key="s" :value="s">{{ label }}</option>
        </select>
      </label>
    </div>
    <div class="field">
      <span>Artículos de normativa relacionados</span>
      <div v-if="articles.length" class="chips">
        <button
          v-for="a in articles"
          :key="a.id"
          class="chip"
          :aria-pressed="articleIds.includes(a.id)"
          @click="articleIds = articleIds.includes(a.id) ? articleIds.filter((x) => x !== a.id) : [...articleIds, a.id]"
        >
          {{ articleLabel(a, true) || a.title }} · {{ a.sourceName }}
        </button>
      </div>
      <p v-else class="hint">Aún no hay artículos. Puede cargarlos en «Normativa».</p>
    </div>
    <p v-if="q?.origin === 'ai'" class="notice notice-warn small">
      Generada por IA: revise el contenido y su referencia normativa antes de aprobarla.
    </p>
    <template #footer>
      <button class="btn" @click="emit('close')">Cancelar</button>
      <button class="btn btn-primary btn-lg" :disabled="busy" data-testid="q-save" @click="save">Guardar pregunta</button>
    </template>
  </Modal>
</template>
