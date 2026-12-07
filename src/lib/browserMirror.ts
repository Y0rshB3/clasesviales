// Cuentas del recuadro de Mi pantalla que muestra la foto de la página proyectada.
// La foto se ve completa dentro del recuadro (como `object-fit: contain`), con
// franjas a los lados o arriba y abajo si las proporciones no coinciden. Un clic
// sobre la foto se convierte en una posición de la página, de 0 a 1.

export interface Box {
  left: number
  top: number
  width: number
  height: number
}

export interface PagePoint {
  /** De 0 (borde izquierdo de la página) a 1 (borde derecho). */
  x: number
  /** De 0 (arriba) a 1 (abajo). */
  y: number
}

/**
 * Dónde queda dibujada la foto dentro de su recuadro. `null` si todavía no se
 * conoce el tamaño de la foto o el recuadro no tiene tamaño.
 */
export function pictureRect(box: Box, naturalWidth: number, naturalHeight: number): Box | null {
  const sizes = [box.width, box.height, naturalWidth, naturalHeight]
  if (sizes.some((n) => !Number.isFinite(n) || n <= 0)) return null
  const scale = Math.min(box.width / naturalWidth, box.height / naturalHeight)
  const width = naturalWidth * scale
  const height = naturalHeight * scale
  return { left: box.left + (box.width - width) / 2, top: box.top + (box.height - height) / 2, width, height }
}

/**
 * Convierte un punto de la ventana (clic o rueda) en una posición de la página.
 * `null` si el punto cae en las franjas, fuera de la foto.
 */
export function pointInPicture(box: Box, naturalWidth: number, naturalHeight: number, clientX: number, clientY: number): PagePoint | null {
  const pic = pictureRect(box, naturalWidth, naturalHeight)
  if (!pic || !Number.isFinite(clientX) || !Number.isFinite(clientY)) return null
  const x = (clientX - pic.left) / pic.width
  const y = (clientY - pic.top) / pic.height
  if (x < 0 || x > 1 || y < 0 || y > 1) return null
  return { x: round(x), y: round(y) }
}

/** Cuatro decimales sobran para una pantalla y dejan los mensajes cortos. */
function round(n: number): number {
  return Math.round(n * 10000) / 10000
}

/**
 * Un giro de la rueda del ratón, en puntos de pantalla (positivo = hacia abajo).
 * El navegador lo informa en puntos, en líneas o en páginas según el ratón.
 */
export function wheelDelta(deltaY: number, deltaMode: number): number {
  if (!Number.isFinite(deltaY)) return 0
  // 0: puntos; 1: líneas; 2: páginas (lo que informa el navegador).
  const factor = deltaMode === 1 ? 40 : deltaMode === 2 ? 800 : 1
  return deltaY * factor
}
