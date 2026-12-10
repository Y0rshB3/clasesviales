<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { BookOpen, GraduationCap, Monitor, Sparkles } from 'lucide-vue-next'
import { api } from '@/services/api'
import { useMonitors } from '@/composables/useMonitors'
import { useUi } from '@/stores/ui'
import { useDemo } from '@/composables/useDemo'
import DurationPicker from '@/components/DurationPicker.vue'
import { starter } from '@/lib/starter'

const router = useRouter()
const ui = useUi()
const step = ref(1)
const { monitors } = useMonitors()
const moduleName = ref('Normas de tránsito')
const className = ref('')
const minutes = ref(90)
const demo = useDemo()

async function finish(createClass: boolean) {
  await ui.attempt(() => ui.updateSettings({ firstRunDone: true }))
  if (!createClass) return router.replace('/')
  const m = await ui.attempt(() => api.modules.create(moduleName.value || 'Mi primer módulo'))
  const c = await ui.attempt(() =>
    api.classes.create({ moduleId: m?.id ?? null, title: className.value || 'Mi primera clase', targetMinutes: minutes.value, templateId: minutes.value <= 75 ? 'builtin:60' : 'builtin:90' }),
  )
  router.replace(c ? `/clases/${c.id}` : '/')
}
</script>

<template>
  <div class="welcome" data-testid="welcome">
    <div class="card welcome-card">
      <div class="row">
        <img src="/favicon.svg" alt="" style="width: 48px" />
        <div class="spacer">
          <h1>Bienvenido a Aula Digital</h1>
          <p class="muted">Prepare y dicte sus clases desde un solo lugar. Tres pasos y listo.</p>
        </div>
        <span class="badge">Paso {{ step }} de 3</span>
      </div>

      <template v-if="step === 1">
        <div class="row" style="align-items: flex-start; gap: 16px; margin-top: 18px">
          <Monitor :size="40" color="var(--blue)" style="flex: 0 0 auto" />
          <div class="col spacer" style="min-width: 0">
            <h2>Su pantalla y la del proyector</h2>
            <p>
              Usted verá <strong>Mi pantalla</strong> (con sus notas, respuestas y controles). Los alumnos solo verán la
              <strong>Pantalla de alumnos</strong> en el proyector, con lo que usted decida mostrar.
            </p>
            <p v-if="monitors.length > 1" class="notice notice-ok">Se detectaron {{ monitors.length }} pantallas. ¡Listo para proyectar!</p>
            <p v-else class="notice">
              Ahora se detecta una sola pantalla. Cuando conecte el proyector, pulse <span class="kbd">Windows</span> + <span class="kbd">P</span> y
              elija «Extender».
            </p>
          </div>
        </div>
      </template>

      <template v-if="step === 2">
        <div class="row" style="align-items: flex-start; gap: 16px; margin-top: 18px">
          <BookOpen :size="40" color="var(--blue)" style="flex: 0 0 auto" />
          <div class="col spacer">
            <h2>Su primer módulo y su primera clase</h2>
            <label class="field"><span>Módulo</span><input v-model="moduleName" class="input" data-testid="welcome-module" /></label>
            <label class="field"><span>Clase</span><input v-model="className" class="input" placeholder="Ej.: Señalización vial" data-testid="welcome-class" /></label>
            <div class="field">
              <span>Duración de la clase</span>
              <DurationPicker v-model="minutes" />
            </div>
          </div>
        </div>
      </template>

      <template v-if="step === 3">
        <div class="row" style="align-items: flex-start; gap: 16px; margin-top: 18px">
          <Sparkles :size="40" color="var(--blue)" style="flex: 0 0 auto" />
          <div class="col spacer" style="min-width: 0">
            <h2>Cómo se trabaja</h2>
            <ol style="line-height: 1.9; margin: 0; padding-left: 20px">
              <li>Arrastre sus PDF y videos a cada parte de la clase.</li>
              <li>Pegue sus preguntas desde Word (la correcta con un asterisco *).</li>
              <li>Pulse <strong>Iniciar clase</strong>: el proyector empieza en espera.</li>
              <li>Use las flechas o su presentador; la tecla <span class="kbd">B</span> oculta la pantalla al instante.</li>
              <li>Todo se guarda solo. Lo que borre va a la papelera.</li>
            </ol>
            <p v-if="starter.phase === 'reading' || starter.phase === 'saving' || starter.phase === 'done'" class="notice notice-ok" data-testid="welcome-manual">
              Aula Digital ya trae el <strong>manual oficial de conducción</strong>: lo encuentra en Normativa, separado por temas.
            </p>
          </div>
        </div>
      </template>

      <div class="notice demo-offer">
        <GraduationCap :size="22" class="icon" />
        <span class="spacer"><strong>¿Quiere verla funcionando primero?</strong> Abra la demostración: clases, preguntas y resultados de ejemplo. Al salir, se borra sola.</span>
        <button class="btn" data-testid="welcome-demo" :disabled="demo.busy.value" @click="demo.start()">Ver la demostración</button>
      </div>

      <div class="row" style="margin-top: 24px">
        <button class="btn btn-ghost" @click="finish(false)">Saltar</button>
        <span class="spacer" />
        <button v-if="step > 1" class="btn btn-lg" @click="step--">Atrás</button>
        <button v-if="step < 3" class="btn btn-primary btn-lg" data-testid="welcome-next" @click="step++">Siguiente</button>
        <button v-else class="btn btn-primary btn-lg" data-testid="welcome-finish" @click="finish(true)">Crear mi clase</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.welcome {
  min-height: 100%;
  display: grid;
  place-items: center;
  padding: 32px;
  background: linear-gradient(160deg, var(--blue-50), var(--bg));
}
.welcome-card {
  width: min(760px, 100%);
  padding: 32px;
}
.demo-offer {
  margin-top: 22px;
  align-items: center;
}
</style>
