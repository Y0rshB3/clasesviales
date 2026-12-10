<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { BookOpen, CircleHelp, Download, Lightbulb, FolderOpen, GraduationCap, History, House, ListChecks, Scale, Settings, Sparkles, MonitorPlay } from 'lucide-vue-next'
import Toasts from './components/Toasts.vue'
import DemoDialogs from './components/DemoDialogs.vue'
import UpdateDialogs from './components/UpdateDialogs.vue'
import { useUpdates } from './composables/useUpdates'
import { platform } from '@shared/platform'
import { useUi } from './stores/ui'
import { useClassroom } from './stores/classroom'
import { useImport } from './composables/useImport'
import { currentDropHandler, dropHint } from './composables/useDrop'
import { t } from './texts/es'
import { loadStarterManual, starter } from './lib/starter'

const route = useRoute()
const router = useRouter()
const ui = useUi()
const classroom = useClassroom()
const { importPaths } = useImport()
const updates = useUpdates()
/** Aviso de versión nueva: no durante una clase ni en la demostración. */
const showUpdateBanner = computed(() => !!updates.state.available && !updates.state.dismissed && !classroom.inProgress && !ui.demoActive)
const dragging = ref(false)
const ready = ref(false)

const bare = computed(() => route.meta.bare === true)
// Pasar de una clase o presentación a otra (por ejemplo, al duplicarla) vuelve a cargar la pantalla.
const viewKey = computed(() => `${ui.dataVersion}:${typeof route.params.id === 'string' ? route.params.id : ''}`)
const aiEnabled = computed(() => (ui.settings?.aiProvider ?? 'none') !== 'none')

onMounted(async () => {
  try {
    const s = await ui.loadSettings()
    await ui.loadDemo()
    await classroom.subscribe()
    if (!s.firstRunDone && route.name !== 'welcome') router.replace('/bienvenida')
    await updates.loadVersion().catch(() => {})
    updates.autoCheck()
  } catch (e) {
    ui.error(e)
  } finally {
    ready.value = true
  }
  // Carga inicial: el manual que viene con la aplicación, una sola vez y sin detener nada.
  void loadStarterManual().then(() => {
    if (starter.phase === 'done') {
      // En la bienvenida solo avisa: «Ver» sacaría al profesor de los tres pasos.
      const see = route.name === 'welcome' ? undefined : { label: 'Ver', run: () => void router.push({ path: '/normativa', query: { fuente: starter.sourceId } }) }
      ui.toast(`«${starter.name}» ya está en Normativa, separado por temas.`, 'ok', see, 10000)
    }
    else if (starter.phase === 'failed' && !ui.settings?.starterWarned) {
      // Se avisa una sola vez; al abrir la aplicación se intenta de nuevo, sin repetir el aviso.
      ui.toast('No se pudo preparar el manual que viene con la aplicación. Puede traerlo en Normativa → Traer artículos.', 'error', undefined, 10000)
      void ui.updateSettings({ starterWarned: true }).catch(() => {})
    }
  })
  platform
    .onFileDrop(
      async (paths) => {
        const h = currentDropHandler()
        if (h) await h(paths)
        else await importPaths(paths)
      },
      (over) => (dragging.value = over),
    )
    .catch(() => {})
})
</script>

<template>
  <div v-if="ready && bare" style="height: 100%"><RouterView :key="viewKey" /></div>
  <div v-else-if="ready" class="shell">
    <aside class="sidebar" aria-label="Navegación">
      <div class="brand">
        <img src="/favicon.svg" alt="" class="brand-logo" />
        <div>{{ t.app }}<small>del Profesor</small></div>
      </div>
      <RouterLink to="/" class="nav-link" exact-active-class="router-link-active"><House :size="20" />{{ t.nav.home }}</RouterLink>
      <RouterLink to="/clases" class="nav-link"><BookOpen :size="20" />{{ t.nav.classes }}</RouterLink>
      <RouterLink to="/materiales" class="nav-link"><FolderOpen :size="20" />{{ t.nav.library }}</RouterLink>
      <RouterLink to="/preguntas" class="nav-link"><ListChecks :size="20" />{{ t.nav.questions }}</RouterLink>
      <RouterLink to="/normativa" class="nav-link"><Scale :size="20" />{{ t.nav.legislation }}</RouterLink>
      <RouterLink to="/dictadas" class="nav-link"><History :size="20" />{{ t.nav.history }}</RouterLink>
      <RouterLink v-if="aiEnabled" to="/asistente" class="nav-link"><Sparkles :size="20" />{{ t.nav.assistant }}</RouterLink>
      <RouterLink to="/ajustes" class="nav-link"><Settings :size="20" />{{ t.nav.settings }}</RouterLink>
      <div class="sidebar-foot">
        <RouterLink v-if="classroom.inProgress" to="/en-clase" class="btn btn-primary btn-block" data-testid="back-to-class">
          <MonitorPlay :size="18" /> Volver a la clase
        </RouterLink>
        <button
          class="nav-link"
          :class="{ 'router-link-active': ui.demoActive }"
          data-testid="nav-demo"
          @click="ui.demoDialog = ui.demoActive ? 'stop' : 'start'"
        >
          <GraduationCap :size="20" />{{ ui.demoActive ? t.nav.demoExit : t.nav.demo }}
        </button>
        <!-- Las dos usan la misma página (Ayuda): se marca solo la que corresponde. -->
        <RouterLink
          to="/ayuda/sugerencias"
          class="nav-link"
          active-class=""
          exact-active-class=""
          :class="{ 'router-link-active': route.name === 'help' && route.params.topic === 'sugerencias' }"
          data-testid="nav-suggestions"
        >
          <Lightbulb :size="20" />Sugerencias
        </RouterLink>
        <RouterLink
          to="/ayuda"
          class="nav-link"
          active-class=""
          exact-active-class=""
          :class="{ 'router-link-active': route.name === 'help' && route.params.topic !== 'sugerencias' }"
        >
          <CircleHelp :size="20" />{{ t.nav.help }}
        </RouterLink>
      </div>
    </aside>
    <main class="main">
      <div v-if="ui.demoActive" class="demo-banner" data-testid="demo-banner">
        <GraduationCap :size="22" style="flex: 0 0 auto" />
        <span class="spacer"><strong>Está viendo la demostración.</strong> Pruebe todo con tranquilidad: sus clases no se tocan y, al salir, esto se borra.</span>
        <button class="btn btn-sm" data-testid="demo-exit" @click="ui.demoDialog = 'stop'">{{ t.nav.demoExit }}</button>
      </div>
      <div v-if="showUpdateBanner" class="update-banner" data-testid="update-banner">
        <Download :size="22" style="flex: 0 0 auto" />
        <span class="spacer"><strong>Hay una versión nueva de Aula Digital ({{ updates.state.available?.version }}).</strong> Puede actualizar cuando quiera.</span>
        <button class="btn btn-sm btn-primary" data-testid="update-open" @click="updates.state.dialog = true">Ver qué trae y actualizar</button>
        <button class="btn btn-sm btn-ghost" data-testid="update-dismiss" @click="updates.state.dismissed = true">Después</button>
      </div>
      <RouterView :key="viewKey" />
    </main>
  </div>
  <div v-if="dragging" class="drop-overlay">{{ dropHint ?? t.dropHere }}</div>
  <DemoDialogs />
  <UpdateDialogs />
  <Toasts />
</template>
