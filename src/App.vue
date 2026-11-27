<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { BookOpen, CircleHelp, FolderOpen, History, House, ListChecks, Scale, Settings, Sparkles, MonitorPlay } from 'lucide-vue-next'
import Toasts from './components/Toasts.vue'
import { platform } from '@shared/platform'
import { useUi } from './stores/ui'
import { useClassroom } from './stores/classroom'
import { useImport } from './composables/useImport'
import { currentDropHandler, dropHint } from './composables/useDrop'
import { t } from './texts/es'

const route = useRoute()
const router = useRouter()
const ui = useUi()
const classroom = useClassroom()
const { importPaths } = useImport()
const dragging = ref(false)
const ready = ref(false)

const bare = computed(() => route.meta.bare === true)
const aiEnabled = computed(() => (ui.settings?.aiProvider ?? 'none') !== 'none')

onMounted(async () => {
  try {
    const s = await ui.loadSettings()
    await classroom.subscribe()
    if (!s.firstRunDone && route.name !== 'welcome') router.replace('/bienvenida')
  } catch (e) {
    ui.error(e)
  } finally {
    ready.value = true
  }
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
  <div v-if="ready && bare" style="height: 100%"><RouterView /></div>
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
        <RouterLink to="/ayuda" class="nav-link"><CircleHelp :size="20" />{{ t.nav.help }}</RouterLink>
      </div>
    </aside>
    <main class="main"><RouterView /></main>
  </div>
  <div v-if="dragging" class="drop-overlay">{{ dropHint ?? t.dropHere }}</div>
  <Toasts />
</template>
