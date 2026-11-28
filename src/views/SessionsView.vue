<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Download, History, RotateCcw, Trash2 } from 'lucide-vue-next'
import type { ClassSummary, SessionDetail, SessionSummary } from '@shared/types'
import { formatDateTime, optionLabel, pct } from '@shared/format'
import { formatMinutes } from '@shared/time'
import { platform } from '@shared/platform'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { fileFilters } from '@/texts/es'
import Modal from '@/components/Modal.vue'

const route = useRoute()
const router = useRouter()
const ui = useUi()
const sessions = ref<SessionSummary[]>([])
const detail = ref<SessionDetail | null>(null)
const reviewDialog = ref(false)
const classes = ref<ClassSummary[]>([])
const reviewClass = ref<string>('')

async function load() {
  sessions.value = (await ui.attempt(() => api.sessions.list())) ?? []
  const id = (route.query.id as string) ?? sessions.value[0]?.id
  detail.value = id ? ((await ui.attempt(() => api.sessions.get(id))) ?? null) : null
}
onMounted(load)
watch(() => route.query.id, load)

const missed = computed(() =>
  (detail.value?.activities ?? []).filter((a) => a.correctPct != null && a.correctPct < 60 && a.questionId).map((a) => a.questionId!),
)

function duration(s: SessionSummary) {
  return s.endedAt ? formatMinutes((s.endedAt - s.startedAt) / 60000) : 'En curso'
}

async function exportCsv() {
  if (!detail.value) return
  const s = detail.value.summary
  const path = await platform.pickSavePath(`resultados-${s.classTitle}.csv`.replace(/[\\/:*?"<>|]/g, ''), fileFilters.csv)
  if (path && (await ui.attempt(() => api.sessions.exportCsv(s.id, path)))) ui.toast('Resultados guardados. Puede abrirlos con Excel.', 'ok')
}

async function openReview() {
  classes.value = (await ui.attempt(() => api.classes.list())) ?? []
  reviewClass.value = classes.value[0]?.id ?? ''
  reviewDialog.value = true
}

async function addReview() {
  if (!reviewClass.value) return
  if (await ui.attempt(() => api.classes.addReview(reviewClass.value, missed.value))) {
    reviewDialog.value = false
    ui.toast('Preguntas agregadas a la parte de repaso.', 'ok', { label: 'Ver clase', run: () => void router.push(`/clases/${reviewClass.value}`) })
  }
}

async function remove() {
  if (!detail.value) return
  await ui.attempt(() => api.sessions.remove(detail.value!.summary.id))
  router.replace('/dictadas')
  await load()
}

function answerOf(activityId: string, alias: string) {
  const a = detail.value?.studentAnswers.find((x) => x.activityId === activityId && x.alias === alias)
  return a ? optionLabel(a.optionIndex) : '—'
}
const aliases = computed(() => [...new Set((detail.value?.studentAnswers ?? []).map((a) => a.alias))])
</script>

<template>
  <div class="page" data-testid="sessions">
    <div class="page-head">
      <div>
        <h1>Clases dictadas</h1>
        <p class="page-sub">Cada vez que dicta una clase queda registrada con sus resultados.</p>
      </div>
    </div>
    <div v-if="!sessions.length" class="card empty">
      <History :size="40" />
      <h3>Todavía no hay clases dictadas</h3>
      <p>Cuando termine una clase, aquí verá qué preguntas costaron más.</p>
    </div>
    <div v-else class="grid" style="grid-template-columns: 320px minmax(0, 1fr); align-items: start">
      <div class="card list" style="padding: 8px">
        <button
          v-for="s in sessions"
          :key="s.id"
          class="list-item clickable"
          style="border: 0; background: none; text-align: left; font: inherit; color: inherit; width: 100%"
          :style="detail?.summary.id === s.id ? 'background: var(--blue-50)' : ''"
          @click="router.replace(`/dictadas?id=${s.id}`)"
        >
          <span class="spacer">
            <strong>{{ s.classTitle }}</strong><br />
            <span class="subtle">{{ formatDateTime(s.startedAt) }}<span v-if="s.groupLabel"> · {{ s.groupLabel }}</span></span>
          </span>
          <span class="badge" :class="s.avgCorrectPct == null ? '' : s.avgCorrectPct >= 70 ? 'badge-ok' : 'badge-warn'">{{ pct(s.avgCorrectPct) }}</span>
        </button>
      </div>

      <div v-if="detail" class="col">
        <div class="card row">
          <div class="spacer">
            <h2>{{ detail.summary.classTitle }}</h2>
            <p class="subtle">
              {{ formatDateTime(detail.summary.startedAt) }} · {{ duration(detail.summary) }}<span v-if="detail.summary.groupLabel">
                · {{ detail.summary.groupLabel }}</span
              >
            </p>
          </div>
          <div class="col" style="gap: 0; text-align: right">
            <strong style="font-size: 28px">{{ pct(detail.summary.avgCorrectPct) }}</strong>
            <span class="subtle">aciertos promedio</span>
          </div>
        </div>
        <div class="row">
          <button class="btn" data-testid="export-csv" @click="exportCsv"><Download :size="18" /> Exportar a Excel</button>
          <button class="btn" :disabled="!missed.length" @click="openReview"><RotateCcw :size="18" /> Repasar las falladas ({{ missed.length }})</button>
          <span class="spacer" />
          <button class="btn btn-ghost" @click="remove"><Trash2 :size="18" /> Eliminar registro</button>
        </div>
        <div v-for="a in detail.activities" :key="a.id" class="card" data-testid="activity-result">
          <div class="row" style="align-items: flex-start">
            <strong class="spacer">{{ a.questionText }}</strong>
            <span class="badge" :class="a.correctPct == null ? '' : a.correctPct >= 60 ? 'badge-ok' : 'badge-danger'">
              {{ a.correctPct == null ? 'Encuesta' : `${pct(a.correctPct)} aciertos` }}
            </span>
          </div>
          <p class="subtle">Respondieron {{ a.answered }} de {{ a.participants }}</p>
          <div class="col" style="gap: 6px; margin-top: 8px">
            <div v-for="(o, i) in a.options" :key="i" class="row small" style="gap: 8px">
              <strong style="width: 22px">{{ optionLabel(i) }}</strong>
              <span style="width: 34%" class="ellipsis" :style="{ color: a.correctIndex === i ? 'var(--ok)' : undefined, fontWeight: a.correctIndex === i ? 700 : 400 }">{{ o }}</span>
              <div class="timebar-track spacer" style="height: 12px">
                <div :class="a.correctIndex === i ? 'k-quiz' : 'k-content'" :style="{ width: `${a.answered ? (a.counts[i] / a.answered) * 100 : 0}%` }" />
              </div>
              <span class="mono" style="width: 30px; text-align: right">{{ a.counts[i] }}</span>
            </div>
          </div>
        </div>
        <p v-if="!detail.activities.length" class="card subtle">En esta clase no se enviaron preguntas a los celulares.</p>
        <div v-if="detail.studentAnswers.length" class="card" style="overflow: auto">
          <h3>Respuestas por alumno</h3>
          <table class="table">
            <thead><tr><th>Alumno</th><th v-for="(a, i) in detail.activities" :key="a.id">P{{ i + 1 }}</th></tr></thead>
            <tbody>
              <tr v-for="al in aliases" :key="al">
                <td>{{ al }}</td>
                <td v-for="a in detail.activities" :key="a.id">{{ answerOf(a.id, al) }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </div>

    <Modal v-if="reviewDialog" title="Repasar las preguntas falladas" @close="reviewDialog = false">
      <p>Se agregarán {{ missed.length }} preguntas (menos del 60 % de aciertos) a la parte de repaso de la clase que elija.</p>
      <label class="field">
        <span>Clase</span>
        <select v-model="reviewClass" class="select">
          <option v-for="c in classes" :key="c.id" :value="c.id">{{ c.title }}</option>
        </select>
      </label>
      <template #footer>
        <button class="btn" @click="reviewDialog = false">Cancelar</button>
        <button class="btn btn-primary" @click="addReview">Agregar al repaso</button>
      </template>
    </Modal>
  </div>
</template>
