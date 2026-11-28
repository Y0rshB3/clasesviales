// Elige un modelo de IA razonable para que el profesor no tenga que saber cuál.
// Gemini: el «flash» estable más nuevo (rápido y con cuota gratuita); se evitan los
// experimentales, de vista previa, de imagen, voz o incrustaciones. Ollama: el primero instalado.

const SPECIAL = /(lite|image|tts|audio|live|thinking|exp|preview|embedding|vision|learnlm|aqa|gemma)/i

function version(name: string): number {
  const m = name.match(/gemini-(\d+(?:\.\d+)?)/i)
  return m ? Number(m[1]) : 0
}

export function recommendedModel(provider: string, models: string[]): string | null {
  if (!models.length) return null
  if (provider !== 'gemini') return models[0]
  const stableFlash = models.filter((m) => /^gemini-\d+(\.\d+)?-flash$/i.test(m))
  if (stableFlash.length) return stableFlash.sort((a, b) => version(b) - version(a))[0]
  const flash = models.filter((m) => /flash/i.test(m) && !SPECIAL.test(m))
  if (flash.length) return flash.sort((a, b) => version(b) - version(a))[0]
  return models.find((m) => !SPECIAL.test(m)) ?? models[0]
}
