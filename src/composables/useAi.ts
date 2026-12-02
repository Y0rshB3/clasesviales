// La IA desde cualquier pantalla: comprueba que esté lista (y elige el modelo si
// falta), pide permiso antes de enviar algo a la IA en línea y permite cancelar.
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import type { AiRequest, AiResult, AiStatus } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { recommendedModel } from '@/lib/aiModels'

export type AiAsk = Partial<Omit<AiRequest, 'jobId'>> & { action: string }

export function useAi() {
  const ui = useUi()
  const router = useRouter()
  const status = ref<AiStatus | null>(null)
  const running = ref<string | null>(null)
  /** Pedido esperando que el profesor acepte enviarlo a la IA en línea. */
  const pendingRemote = ref<{ summary: string; resolve: (ok: boolean) => void } | null>(null)

  /**
   * Comprueba la IA; si hay modelos pero ninguno elegido, elige el recomendado.
   * Si no está lista, avisa (salvo con `quiet`) y devuelve `null`.
   */
  async function ready(opts: { quiet?: boolean } = {}): Promise<AiStatus | null> {
    let st = (await ui.attempt(() => api.ai.status())) ?? null
    if (st && !st.available && st.models.length) {
      const field = st.provider === 'gemini' ? 'geminiModel' : st.provider === 'ollama' ? 'ollamaModel' : null
      const pick = recommendedModel(st.provider, st.models)
      if (field && pick) {
        const s = await ui.attempt(() => api.settings.update({ [field]: pick }))
        if (s) ui.settings = s
        st = (await ui.attempt(() => api.ai.status())) ?? st
      }
    }
    status.value = st
    if (!st?.available) {
      if (opts.quiet) return null
      ui.toast(st?.message || 'La IA no está configurada.', 'error', { label: 'Ir a Ajustes', run: () => void router.push('/ajustes') }, 9000)
      return null
    }
    return st
  }

  /** Con la IA en línea, el profesor confirma qué se envía. Con la local, no hace falta. */
  function consent(summary: string): Promise<boolean> {
    if (!status.value?.remote) return Promise.resolve(true)
    return new Promise((resolve) => (pendingRemote.value = { summary, resolve }))
  }
  function answerConsent(ok: boolean) {
    pendingRemote.value?.resolve(ok)
    pendingRemote.value = null
  }

  async function run(ask: AiAsk): Promise<AiResult | null> {
    const req: AiRequest = {
      action: ask.action,
      topic: ask.topic ?? '',
      count: ask.count ?? null,
      difficulty: ask.difficulty ?? '',
      optionCount: ask.optionCount ?? null,
      minutes: ask.minutes ?? null,
      articleIds: ask.articleIds ?? [],
      text: ask.text ?? '',
      jobId: crypto.randomUUID(),
    }
    running.value = req.jobId
    try {
      const r = (await ui.attempt(() => api.ai.run(req))) ?? null
      for (const w of r?.warnings ?? []) ui.toast(w, 'info')
      return running.value === req.jobId ? r : null
    } finally {
      if (running.value === req.jobId) running.value = null
    }
  }

  async function cancel() {
    const id = running.value
    running.value = null
    if (id) await api.ai.cancel(id).catch(() => {})
  }

  const waitMessage = () =>
    status.value?.remote ? 'Consultando a Gemini en línea… suele tardar unos segundos.' : 'La IA de este equipo está trabajando: puede tardar un poco según el equipo.'

  return { status, running, pendingRemote, ready, consent, answerConsent, run, cancel, waitMessage }
}
