// El recuadro de Mi pantalla muestra la foto de la página proyectada. Un clic sobre
// la foto debe llegar al mismo punto de la página, aunque el recuadro y la foto no
// tengan la misma proporción (franjas a los lados, o arriba y abajo).
import { describe, expect, it } from 'vitest'
import { pictureRect, pointInPicture, wheelDelta } from '../../src/lib/browserMirror'

describe('foto de la página proyectada: dónde cae un clic', () => {
  it('misma proporción: la foto ocupa todo el recuadro', () => {
    const box = { left: 100, top: 50, width: 800, height: 450 }
    expect(pictureRect(box, 1920, 1080)).toEqual(box)
    expect(pointInPicture(box, 1920, 1080, 100, 50)).toEqual({ x: 0, y: 0 })
    expect(pointInPicture(box, 1920, 1080, 900, 500)).toEqual({ x: 1, y: 1 })
    expect(pointInPicture(box, 1920, 1080, 500, 275)).toEqual({ x: 0.5, y: 0.5 })
    expect(pointInPicture(box, 1920, 1080, 300, 162.5)).toEqual({ x: 0.25, y: 0.25 })
  })

  it('recuadro más ancho que la foto: franjas a los lados', () => {
    // Foto 4:3 en un recuadro 16:9 de 800×450 → se dibuja de 600×450, con 100 de franja a cada lado.
    const box = { left: 0, top: 0, width: 800, height: 450 }
    expect(pictureRect(box, 1024, 768)).toEqual({ left: 100, top: 0, width: 600, height: 450 })
    expect(pointInPicture(box, 1024, 768, 400, 225)).toEqual({ x: 0.5, y: 0.5 })
    expect(pointInPicture(box, 1024, 768, 100, 0)).toEqual({ x: 0, y: 0 })
    expect(pointInPicture(box, 1024, 768, 250, 90)).toEqual({ x: 0.25, y: 0.2 })
    // En la franja no hay página: no se envía nada.
    expect(pointInPicture(box, 1024, 768, 50, 225)).toBeNull()
    expect(pointInPicture(box, 1024, 768, 750, 225)).toBeNull()
  })

  it('recuadro más alto que la foto: franjas arriba y abajo', () => {
    // Foto 16:9 en un recuadro de 800×600 → se dibuja de 800×450, con 75 de franja arriba y abajo.
    const box = { left: 20, top: 10, width: 800, height: 600 }
    expect(pictureRect(box, 1600, 900)).toEqual({ left: 20, top: 85, width: 800, height: 450 })
    expect(pointInPicture(box, 1600, 900, 420, 310)).toEqual({ x: 0.5, y: 0.5 })
    expect(pointInPicture(box, 1600, 900, 820, 535)).toEqual({ x: 1, y: 1 })
    expect(pointInPicture(box, 1600, 900, 420, 40)).toBeNull()
    expect(pointInPicture(box, 1600, 900, 420, 580)).toBeNull()
  })

  it('una foto más pequeña que el recuadro se agranda igual (como en la pantalla)', () => {
    const box = { left: 0, top: 0, width: 1280, height: 720 }
    expect(pictureRect(box, 640, 360)).toEqual(box)
    expect(pointInPicture(box, 640, 360, 320, 180)).toEqual({ x: 0.25, y: 0.25 })
  })

  it('fuera del recuadro, o sin foto todavía, no hay punto', () => {
    const box = { left: 0, top: 0, width: 800, height: 450 }
    expect(pointInPicture(box, 1920, 1080, -1, 10)).toBeNull()
    expect(pointInPicture(box, 1920, 1080, 10, 451)).toBeNull()
    expect(pointInPicture(box, 0, 0, 10, 10)).toBeNull()
    expect(pointInPicture({ left: 0, top: 0, width: 0, height: 0 }, 1920, 1080, 0, 0)).toBeNull()
    expect(pointInPicture(box, 1920, 1080, Number.NaN, 10)).toBeNull()
    expect(pictureRect(box, Number.NaN, 1080)).toBeNull()
  })

  it('las posiciones van siempre de 0 a 1, con pocos decimales', () => {
    const box = { left: 3, top: 7, width: 777, height: 437 }
    for (const [cx, cy] of [[3, 7], [400, 200], [779.9, 443.9], [123.456, 321.987]]) {
      const p = pointInPicture(box, 1920, 1080, cx, cy)
      if (!p) continue
      expect(p.x).toBeGreaterThanOrEqual(0)
      expect(p.x).toBeLessThanOrEqual(1)
      expect(p.y).toBeGreaterThanOrEqual(0)
      expect(p.y).toBeLessThanOrEqual(1)
      expect(String(p.x).length).toBeLessThanOrEqual(6)
    }
  })

  it('la rueda del ratón se pasa a puntos de pantalla', () => {
    expect(wheelDelta(120, 0)).toBe(120)
    expect(wheelDelta(-3, 1)).toBe(-120)
    expect(wheelDelta(1, 2)).toBe(800)
    expect(wheelDelta(Number.NaN, 0)).toBe(0)
  })
})
