// Comparar temas como lo hace el núcleo: minúsculas y vocales sin tilde (la ñ se conserva).
export function tagKey(t: string): string {
  return t
    .toLowerCase()
    .replace(/[áàäâ]/g, 'a')
    .replace(/[éèëê]/g, 'e')
    .replace(/[íìïî]/g, 'i')
    .replace(/[óòöô]/g, 'o')
    .replace(/[úùüû]/g, 'u')
}

/** Agrega temas escritos (separados por comas) sin repetir; usa la forma que ya existe si la hay. */
export function addTags(current: string[], raw: string, known: string[] = []): string[] {
  const next = [...current]
  for (const part of raw.split(',')) {
    const t = part.trim().replace(/^#+/, '').replace(/\s+/g, ' ').slice(0, 40)
    if (!t) continue
    const spelled = known.find((k) => tagKey(k) === tagKey(t)) ?? t
    if (!next.some((x) => tagKey(x) === tagKey(spelled))) next.push(spelled)
  }
  return next
}
