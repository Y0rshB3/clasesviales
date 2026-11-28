<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { BookOpen, GraduationCap, Monitor, Play, Plus, Smartphone, Sparkles, TriangleAlert, Pencil, Wifi } from 'lucide-vue-next'
import type { AiStatus, HomeSummary, MonitorInfo } from '@shared/types'
import { formatDate, pct } from '@shared/format'
import { formatMinutes } from '@shared/time'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { useClassroom } from '@/stores/classroom'
import { greeting } from '@/texts/es'
import { useDemo } from '@/composables/useDemo'
import NewClassDialog from '@/components/NewClassDialog.vue'
import StartClassDialog from '@/components/StartClassDialog.vue'

const router = useRouter()
const ui = useUi()
const classroom = useClassroom()
const home = ref<HomeSummary | null>(null)
const monitors = ref<MonitorInfo[]>([])
const ai = ref<AiStatus | null>(null)
const showNew = ref(false)
const startId = ref<string | null>(null)
const demo = useDemo()

const todayRaw = new Intl.DateTimeFormat('es', { weekday: 'long', day: 'numeric', month: 'long' }).format(new Date())
const today = todayRaw.charAt(0).toUpperCase() + todayRaw.slice(1)

onMounted(async () => {
  home.value = (await ui.attempt(() => api.home())) ?? null
  monitors.value = (await ui.attempt(() => api.projection.monitors())) ?? []
  if ((ui.settings?.aiProvider ?? 'none') !== 'none') ai.value = (await ui.attempt(() => api.ai.status())) ?? null
})

const projectorOk = computed(() => monitors.value.some((m) => !m.isMainWindow))
</script>

<template>
  <div class="page" data-testid="home">
    <div class="page-head">
      <div>
        <h1>{{ greeting() }}</h1>
        <p class="page-sub">{{ today }}</p>
      </div>
      <span class="spacer" />
      <button class="btn btn-primary btn-lg" data-testid="new-class" @click="showNew = true"><Plus :size="20" /> Nueva clase</button>
    </div>

    <div v-if="classroom.inProgress" class="notice notice-ok">
      <Play :size="20" class="icon" />
      <div class="spacer">
        <strong>Clase en curso: {{ classroom.session?.class.title }}</strong>
        <p class="small">Puede volver a ella en cualquier momento.</p>
      </div>
      <RouterLink to="/en-clase" class="btn btn-primary">Volver a la clase</RouterLink>
    </div>

    <!-- Continuar -->
    <section v-if="home?.nextClass" class="card" style="padding: 24px" data-testid="continue-card">
      <p class="subtle" style="text-transform: uppercase; letter-spacing: 0.05em; font-weight: 650">Continuar</p>
      <div class="row" style="margin-top: 6px">
        <div class="spacer">
          <h2 style="font-size: 24px">{{ home.nextClass.title }}</h2>
          <p class="muted">
            {{ home.nextClass.moduleName ?? 'Sin módulo' }} · {{ home.nextClass.blockCount }} partes ·
            {{ formatMinutes(home.nextClass.plannedMinutes) }} planificados de {{ formatMinutes(home.nextClass.targetMinutes) }}
          </p>
        </div>
        <button class="btn btn-lg" @click="router.push(`/clases/${home.nextClass.id}`)"><Pencil :size="18" /> Preparar</button>
        <button class="btn btn-primary btn-xl" data-testid="start-next" @click="startId = home.nextClass.id">
          <Play :size="22" /> Iniciar clase
        </button>
      </div>
    </section>
    <section v-else-if="home" class="card empty">
      <BookOpen :size="40" />
      <h3>Todavía no tiene clases</h3>
      <p>Cree su primera clase: elija cuánto dura (1 h, 1 h 30 min, 2 h u otra duración) y suelte sus archivos.</p>
      <div class="row" style="justify-content: center; flex-wrap: wrap">
        <button class="btn btn-primary btn-lg" @click="showNew = true"><Plus :size="20" /> Crear mi primera clase</button>
        <button class="btn btn-lg" data-testid="home-demo" :disabled="demo.busy.value" @click="demo.start()">
          <GraduationCap :size="20" /> Ver la demostración
        </button>
      </div>
    </section>

    <!-- Estado -->
    <div class="grid grid-3">
      <div class="card row" style="align-items: flex-start">
        <Monitor :size="26" :color="projectorOk ? 'var(--ok)' : 'var(--warn)'" />
        <div class="spacer col" style="gap: 4px">
          <h3>Proyector</h3>
          <p v-if="projectorOk" class="small muted">{{ monitors.length }} pantallas detectadas. Listo para proyectar.</p>
          <p v-else class="small muted">
            Solo se detecta una pantalla. Conecte el proyector y pulse <span class="kbd">Windows</span> + <span class="kbd">P</span> →
            «Extender».
          </p>
          <RouterLink to="/ayuda/proyector" class="small">Cómo conectar el proyector</RouterLink>
        </div>
      </div>
      <div class="card row" style="align-items: flex-start">
        <Smartphone :size="26" color="var(--blue)" />
        <div class="spacer col" style="gap: 4px">
          <h3>Preguntas con celular</h3>
          <p class="small muted">Los alumnos responden por el WiFi del aula, sin Internet.</p>
          <RouterLink to="/ajustes#celulares" class="small"><Wifi :size="14" /> Probar con mi celular</RouterLink>
        </div>
      </div>
      <div class="card row" style="align-items: flex-start">
        <Sparkles :size="26" :color="ai?.available ? 'var(--ok)' : 'var(--subtle)'" />
        <div class="spacer col" style="gap: 4px">
          <h3>Asistente IA</h3>
          <p class="small muted">{{ ai ? ai.message : 'Desactivado. La aplicación funciona igual sin IA.' }}</p>
          <RouterLink to="/ajustes#ia" class="small">Configurar</RouterLink>
        </div>
      </div>
    </div>

    <div v-if="home && (home.missingResourceCount || home.draftQuestionCount)" class="col">
      <div v-if="home.missingResourceCount" class="notice notice-warn">
        <TriangleAlert :size="20" class="icon" />
        <span class="spacer">{{ home.missingResourceCount }} materiales tienen problemas (falta el archivo o no se pueden reproducir).</span>
        <RouterLink to="/materiales" class="btn btn-sm">Revisar</RouterLink>
      </div>
      <div v-if="home.draftQuestionCount" class="notice">
        <Sparkles :size="20" class="icon" />
        <span class="spacer">{{ home.draftQuestionCount }} preguntas en borrador esperan su revisión.</span>
        <RouterLink to="/preguntas?estado=draft" class="btn btn-sm">Revisar</RouterLink>
      </div>
    </div>
    <p v-if="home?.onlineResourceCount" class="subtle">
      {{ home.onlineResourceCount }} enlaces en línea necesitan Internet; el resto de sus materiales funciona sin conexión.
    </p>

    <div class="grid grid-2">
      <section class="card">
        <div class="card-head"><h2>Clases recientes</h2><span class="spacer" /><RouterLink to="/clases" class="small">Ver todas</RouterLink></div>
        <div class="list">
          <div v-for="c in home?.recentClasses ?? []" :key="c.id" class="list-item clickable" @click="router.push(`/clases/${c.id}`)">
            <BookOpen :size="20" color="var(--blue)" />
            <div class="spacer">
              <strong>{{ c.title }}</strong>
              <p class="subtle">{{ c.moduleName ?? 'Sin módulo' }} · {{ formatMinutes(c.targetMinutes) }}</p>
            </div>
            <button class="btn btn-sm" @click.stop="startId = c.id"><Play :size="16" /> Iniciar</button>
          </div>
          <p v-if="home && !home.recentClasses.length" class="subtle">Aún no hay clases.</p>
        </div>
      </section>
      <section class="card">
        <div class="card-head"><h2>Clases dictadas</h2><span class="spacer" /><RouterLink to="/dictadas" class="small">Ver todas</RouterLink></div>
        <div class="list">
          <div v-for="s in home?.recentSessions ?? []" :key="s.id" class="list-item clickable" @click="router.push(`/dictadas?id=${s.id}`)">
            <div class="spacer">
              <strong>{{ s.classTitle }}</strong>
              <p class="subtle">{{ formatDate(s.startedAt) }}<span v-if="s.groupLabel"> · {{ s.groupLabel }}</span></p>
            </div>
            <span class="badge" :class="s.avgCorrectPct == null ? '' : s.avgCorrectPct >= 70 ? 'badge-ok' : 'badge-warn'">
              {{ s.avgCorrectPct == null ? `${s.activityCount} preguntas` : `${pct(s.avgCorrectPct)} aciertos` }}
            </span>
          </div>
          <p v-if="home && !home.recentSessions.length" class="subtle">Cuando dicte una clase, aparecerá aquí con sus resultados.</p>
        </div>
      </section>
    </div>

    <NewClassDialog v-if="showNew" @close="showNew = false" @created="(id) => router.push(`/clases/${id}`)" />
    <StartClassDialog v-if="startId" :class-id="startId" @close="startId = null" />
  </div>
</template>
