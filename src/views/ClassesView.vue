<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { BookOpen, Copy, FolderPlus, LayoutTemplate, Pencil, Play, Plus, Trash2 } from 'lucide-vue-next'
import type { ClassSummary, ClassTemplate, Module, ModuleWithClasses } from '@shared/types'
import { formatMinutes } from '@shared/time'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import NewClassDialog from '@/components/NewClassDialog.vue'
import StartClassDialog from '@/components/StartClassDialog.vue'
import Modal from '@/components/Modal.vue'

const router = useRouter()
const ui = useUi()
const overview = ref<ModuleWithClasses[]>([])
const templates = ref<ClassTemplate[]>([])
const newFor = ref<string | null | undefined>(undefined)
const startId = ref<string | null>(null)
const moduleDialog = ref<{ id: string | null; name: string; description: string } | null>(null)

async function load() {
  overview.value = (await ui.attempt(() => api.classes.overview())) ?? []
  templates.value = ((await ui.attempt(() => api.classes.templates())) ?? []).filter((t) => !t.builtin)
}
onMounted(load)

async function saveModule() {
  const m = moduleDialog.value
  if (!m) return
  const r = await ui.attempt(() => (m.id ? api.modules.update(m.id, m.name, m.description) : api.modules.create(m.name, m.description)))
  if (r) {
    moduleDialog.value = null
    await load()
  }
}

async function removeModule(m: Module) {
  const r = await ui.attempt(() => api.modules.remove(m.id))
  if (r === undefined) return
  await load()
  ui.toast(`Módulo «${m.name}» enviado a la papelera (con sus clases).`, 'info', {
    label: 'Deshacer',
    run: async () => {
      await api.trash.restore('modules', m.id)
      await load()
    },
  })
}

async function duplicate(c: ClassSummary, asTemplate = false) {
  const r = await ui.attempt(() => api.classes.duplicate(c.id, asTemplate))
  if (!r) return
  await load()
  ui.toast(asTemplate ? `«${c.title}» se guardó como plantilla.` : `Se creó «${r.title}».`, 'ok')
}

async function removeClass(c: ClassSummary) {
  const r = await ui.attempt(() => api.classes.remove(c.id))
  if (r === undefined) return
  await load()
  ui.toast(`Clase «${c.title}» enviada a la papelera.`, 'info', {
    label: 'Deshacer',
    run: async () => {
      await api.trash.restore('classes', c.id)
      await load()
    },
  })
}
</script>

<template>
  <div class="page" data-testid="classes">
    <div class="page-head">
      <div>
        <h1>Mis clases</h1>
        <p class="page-sub">Organizadas por módulos. Cada clase se prepara una vez y se puede dictar a varios grupos.</p>
      </div>
      <span class="spacer" />
      <button class="btn btn-lg" data-testid="new-module" @click="moduleDialog = { id: null, name: '', description: '' }">
        <FolderPlus :size="20" /> Nuevo módulo
      </button>
      <button class="btn btn-primary btn-lg" @click="newFor = null"><Plus :size="20" /> Nueva clase</button>
    </div>

    <div v-if="!overview.length" class="card empty">
      <BookOpen :size="40" />
      <h3>Empiece creando un módulo</h3>
      <p>Por ejemplo: «Normas de tránsito», «Señalización», «Mecánica básica».</p>
      <button class="btn btn-primary btn-lg" @click="moduleDialog = { id: null, name: '', description: '' }">Crear módulo</button>
    </div>

    <section v-for="group in overview" :key="group.module?.id ?? 'none'" class="card" :data-testid="`module-${group.module?.name ?? 'sin'}`">
      <div class="card-head">
        <h2>{{ group.module?.name ?? 'Clases sin módulo' }}</h2>
        <span class="badge">{{ group.classes.length }} clases</span>
        <span class="spacer" />
        <template v-if="group.module">
          <button class="btn btn-sm" @click="moduleDialog = { id: group.module.id, name: group.module.name, description: group.module.description }">
            <Pencil :size="16" /> Renombrar
          </button>
          <button class="btn btn-sm btn-ghost" aria-label="Eliminar módulo" @click="removeModule(group.module)"><Trash2 :size="16" /></button>
          <button class="btn btn-sm btn-primary" @click="newFor = group.module.id"><Plus :size="16" /> Clase</button>
        </template>
      </div>
      <p v-if="group.module?.description" class="muted small" style="margin: -6px 0 10px">{{ group.module.description }}</p>
      <div class="grid grid-auto">
        <div v-for="c in group.classes" :key="c.id" class="card" style="box-shadow: none; display: grid; gap: 8px" :data-testid="`class-card-${c.title}`">
          <div class="row">
            <strong class="spacer ellipsis" style="font-size: 17px">{{ c.title }}</strong>
          </div>
          <p class="subtle">
            {{ c.blockCount }} partes · {{ c.itemCount }} elementos ·
            <span :style="{ color: c.plannedMinutes > c.targetMinutes ? 'var(--warn)' : undefined }">
              {{ formatMinutes(c.plannedMinutes) }} de {{ formatMinutes(c.targetMinutes) }}
            </span>
          </p>
          <div class="row">
            <button class="btn btn-sm" @click="router.push(`/clases/${c.id}`)"><Pencil :size="16" /> Preparar</button>
            <button class="btn btn-sm btn-primary" @click="startId = c.id"><Play :size="16" /> Iniciar</button>
            <span class="spacer" />
            <button class="btn btn-sm btn-ghost btn-icon" title="Duplicar" aria-label="Duplicar" @click="duplicate(c)"><Copy :size="16" /></button>
            <button class="btn btn-sm btn-ghost btn-icon" title="Guardar como plantilla" aria-label="Guardar como plantilla" @click="duplicate(c, true)">
              <LayoutTemplate :size="16" />
            </button>
            <button class="btn btn-sm btn-ghost btn-icon" title="Eliminar" aria-label="Eliminar clase" @click="removeClass(c)"><Trash2 :size="16" /></button>
          </div>
        </div>
        <p v-if="!group.classes.length" class="subtle">Este módulo aún no tiene clases.</p>
      </div>
    </section>

    <section v-if="templates.length" class="card">
      <div class="card-head"><LayoutTemplate :size="20" /><h2>Mis plantillas</h2></div>
      <div class="list">
        <div v-for="t in templates" :key="t.id" class="list-item">
          <div class="spacer">
            <strong>{{ t.name }}</strong>
            <p class="subtle">{{ t.blocks.map((b) => b.title).join(' · ') }}</p>
          </div>
          <button class="btn btn-sm" @click="router.push(`/clases/${t.id}`)"><Pencil :size="16" /> Editar</button>
          <button class="btn btn-sm btn-ghost" aria-label="Eliminar plantilla" @click="api.classes.remove(t.id).then(load)"><Trash2 :size="16" /></button>
        </div>
      </div>
    </section>

    <Modal v-if="moduleDialog" :title="moduleDialog.id ? 'Renombrar módulo' : 'Nuevo módulo'" @close="moduleDialog = null">
      <label class="field">
        <span>Nombre</span>
        <input v-model="moduleDialog.name" class="input" placeholder="Ej.: Normas de tránsito" autofocus data-testid="module-name" @keydown.enter="saveModule" />
      </label>
      <label class="field">
        <span>Descripción (opcional)</span>
        <textarea v-model="moduleDialog.description" class="textarea" />
      </label>
      <template #footer>
        <button class="btn" @click="moduleDialog = null">Cancelar</button>
        <button class="btn btn-primary" data-testid="save-module" @click="saveModule">Guardar</button>
      </template>
    </Modal>
    <NewClassDialog v-if="newFor !== undefined" :module-id="newFor" @close="newFor = undefined" @created="(id) => router.push(`/clases/${id}`)" />
    <StartClassDialog v-if="startId" :class-id="startId" @close="startId = null" />
  </div>
</template>
