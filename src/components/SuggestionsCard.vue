<script setup lang="ts">
// Ayuda → «Sugerencias y problemas»: el profesor escribe ideas, cosas que no
// funcionaron o preguntas. Se guardan en este equipo y él decide cuándo enviarlas
// (WhatsApp o correo si esta copia los trae configurados, o copiando el texto).
import { computed, onMounted, ref } from 'vue'
import { Copy, Lightbulb, Mail, MessageCircle, Send, Trash2 } from 'lucide-vue-next'
import type { Suggestion, SuggestionKind } from '@shared/types'
import { platform } from '@shared/platform'
import { mailUrl, suggestionKinds, suggestionsMessage, suggestionTargets, whatsappUrl } from '@/lib/suggestions'
import { useUpdates } from '@/composables/useUpdates'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'

const ui = useUi()
const { state: updates } = useUpdates()
const list = ref<Suggestion[]>([])
const kind = ref<SuggestionKind>('idea')
const text = ref('')
const saving = ref(false)

const unsent = computed(() => list.value.filter((s) => !s.sentAt))
const day = (ms: number) => new Date(ms).toLocaleDateString('es-CO', { day: 'numeric', month: 'long', year: 'numeric' })

async function load() {
  list.value = (await ui.attempt(() => api.suggestions.list())) ?? []
}
onMounted(load)

async function save() {
  const written = text.value
  if (!written.trim()) return ui.toast('Escriba su sugerencia o lo que pasó.', 'error')
  saving.value = true
  const r = await ui.attempt(() => api.suggestions.create(kind.value, written))
  saving.value = false
  if (!r) return
  // Si mientras se guardaba ya empezó a escribir otra, no se le borra.
  if (text.value === written) text.value = ''
  await load()
  ui.toast('Sugerencia guardada. Envíela cuando quiera con los botones de abajo.', 'ok')
}

async function markSent() {
  const ids = unsent.value.map((s) => s.id)
  if (!ids.length) return
  if ((await ui.attempt(() => api.suggestions.markSent(ids))) === undefined) return
  await load()
}

const message = () => suggestionsMessage(unsent.value, updates.currentVersion)

async function sendWhatsapp() {
  await platform.openExternal(whatsappUrl(suggestionTargets.whatsapp, message()))
  await markSent()
  ui.toast('Se abrió WhatsApp con sus sugerencias. Solo falta pulsar «Enviar» allí.', 'ok')
}

async function sendMail() {
  await platform.openExternal(mailUrl(suggestionTargets.email, message()))
  await markSent()
  ui.toast('Se abrió el correo con sus sugerencias. Solo falta pulsar «Enviar» allí.', 'ok')
}

async function copy() {
  const t = message()
  try {
    await navigator.clipboard.writeText(t)
  } catch {
    const area = document.createElement('textarea')
    area.value = t
    document.body.appendChild(area)
    area.select()
    document.execCommand('copy')
    area.remove()
  }
  ui.toast('Copiado. Péguelo en WhatsApp o en un correo para enviarlo.', 'ok', { label: 'Ya las envié', run: markSent }, 8000)
}

async function remove(s: Suggestion) {
  if ((await ui.attempt(() => api.suggestions.remove(s.id))) === undefined) return
  await load()
}
</script>

<template>
  <section id="sugerencias" class="card col" data-testid="help-suggestions">
    <div class="row">
      <Lightbulb :size="26" color="var(--blue)" style="flex: 0 0 auto" />
      <h2 class="spacer">Sugerencias y problemas</h2>
    </div>
    <p class="muted" style="margin: 0">
      ¿Una idea para mejorar, algo que no funcionó o una pregunta? Escríbalo aquí. Se guarda en este equipo y usted decide cuándo enviarlo a quien le
      instaló Aula Digital. Con sus sugerencias salen las versiones nuevas.
    </p>
    <div class="chips" role="radiogroup" aria-label="Tipo">
      <button
        v-for="(label, k) in suggestionKinds"
        :key="k"
        class="chip"
        role="radio"
        :aria-checked="kind === k"
        :aria-pressed="kind === k"
        :data-testid="`suggestion-kind-${k}`"
        @click="kind = k"
      >
        {{ label }}
      </button>
    </div>
    <textarea
      v-model="text"
      class="textarea"
      rows="3"
      :placeholder="
        kind === 'problem'
          ? 'Cuente qué estaba haciendo y qué pasó. Ej.: Al proyectar el video no se escuchó el sonido.'
          : kind === 'question'
            ? 'Ej.: ¿Cómo paso mis clases a otro computador?'
            : 'Ej.: Me gustaría poder imprimir las preguntas como examen.'
      "
      aria-label="Su sugerencia"
      data-testid="suggestion-text"
    />
    <div><button class="btn btn-primary" :disabled="saving" data-testid="suggestion-save" @click="save">Guardar</button></div>

    <template v-if="list.length">
      <h3 style="margin: 8px 0 0">Mis sugerencias</h3>
      <div class="list">
        <div v-for="s in list" :key="s.id" class="list-item" style="align-items: flex-start" data-testid="suggestion-item">
          <div class="spacer col" style="gap: 4px; min-width: 0">
            <span class="row" style="gap: 6px">
              <span class="badge badge-blue">{{ suggestionKinds[s.kind] }}</span>
              <span class="subtle small">{{ day(s.createdAt) }}</span>
              <span v-if="s.sentAt" class="badge badge-ok" data-testid="suggestion-sent">Enviada</span>
              <span v-else class="badge badge-warn" data-testid="suggestion-unsent">Sin enviar</span>
            </span>
            <p style="margin: 0; white-space: pre-wrap">{{ s.text }}</p>
          </div>
          <button class="btn btn-ghost btn-icon btn-sm" aria-label="Borrar sugerencia" data-testid="suggestion-delete" @click="remove(s)"><Trash2 :size="16" /></button>
        </div>
      </div>
      <div v-if="unsent.length" class="row" style="flex-wrap: wrap" data-testid="suggestion-send">
        <span class="small"><Send :size="16" style="vertical-align: -3px" /> Enviar {{ unsent.length === 1 ? 'la que falta' : `las ${unsent.length} que faltan` }}:</span>
        <button v-if="suggestionTargets.whatsapp" class="btn btn-primary btn-sm" data-testid="suggestion-whatsapp" @click="sendWhatsapp">
          <MessageCircle :size="16" /> Por WhatsApp
        </button>
        <button v-if="suggestionTargets.email" class="btn btn-sm" data-testid="suggestion-mail" @click="sendMail"><Mail :size="16" /> Por correo</button>
        <button class="btn btn-sm" data-testid="suggestion-copy" @click="copy"><Copy :size="16" /> Copiar el texto</button>
        <button class="btn btn-ghost btn-sm" data-testid="suggestion-mark-sent" @click="markSent">Ya las envié</button>
      </div>
    </template>
  </section>
</template>
