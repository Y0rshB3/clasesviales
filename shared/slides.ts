// Utilidades de diapositivas (compartidas por el editor y la proyección).
import type { PublicSlide, Slide, SlideTheme } from './types'

/** Líneas de viñetas: sin vacías y sin guiones o puntos iniciales. */
export function bulletLines(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((l) => l.replace(/^\s*([-•*·]|\d+[.)])\s+/, '').trim())
    .filter((l) => l.length > 0)
}

/** Versión que se proyecta: nunca incluye las notas privadas. */
export function toPublic(s: Slide, theme: SlideTheme): PublicSlide {
  return {
    layout: s.layout,
    theme,
    title: s.title,
    body: s.body,
    imageId: s.layout === 'image_text' ? s.imageId : null,
    leftTitle: s.leftTitle,
    left: s.left,
    rightTitle: s.rightTitle,
    right: s.right,
  }
}
