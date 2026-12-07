// Texto de las sugerencias para enviarlas por WhatsApp o correo, y a dónde.
import type { Suggestion, SuggestionKind } from '@shared/types'

export const suggestionKinds: Record<SuggestionKind, string> = {
  idea: 'Una idea',
  problem: 'Algo no funciona',
  question: 'Una pregunta',
}

const day = (ms: number) => new Date(ms).toLocaleDateString('es-CO', { day: 'numeric', month: 'short', year: 'numeric' })

/** Todas en un solo mensaje, con la versión de la aplicación. */
export function suggestionsMessage(list: Suggestion[], version: string): string {
  const lines = list.map((s, i) => `${i + 1}. ${suggestionKinds[s.kind]} (${day(s.createdAt)}): ${s.text}`)
  return [`Sugerencias para Aula Digital (versión ${version || list[0]?.appVersion || '?'})`, '', ...lines].join('\n')
}

/** Solo números, con el indicativo del país (57 para Colombia si no lo trae). */
export function whatsappNumber(raw: string | undefined): string {
  const digits = (raw ?? '').replace(/\D/g, '')
  if (!digits) return ''
  return digits.length === 10 && digits.startsWith('3') ? `57${digits}` : digits
}

export function whatsappUrl(number: string, text: string): string {
  return `https://wa.me/${number}?text=${encodeURIComponent(text)}`
}

export function mailUrl(email: string, text: string): string {
  return `mailto:${email}?subject=${encodeURIComponent('Sugerencias para Aula Digital')}&body=${encodeURIComponent(text)}`
}

/** Destinos que trae esta copia de la aplicación (se fijan al compilar el instalador). */
export const suggestionTargets = {
  email: (import.meta.env.VITE_SUGERENCIAS_CORREO ?? '').trim(),
  whatsapp: whatsappNumber(import.meta.env.VITE_SUGERENCIAS_WHATSAPP),
}
