// La política de seguridad de la aplicación (CSP) y los reproductores incrustados
// deben decir lo mismo: si el núcleo incrusta un reproductor que la política no
// permite, el video queda en blanco en la pantalla de alumnos sin ningún aviso.
// También se comprueba que las páginas de la aplicación no se puedan meter dentro
// de una página ajena y que no se ejecute código de otros sitios.
import { describe, expect, it } from 'vitest'
import tauriConf from '../../src-tauri/tauri.conf.json'
import onlineVideoRs from '../../crates/aula-core/src/online_video.rs?raw'
import playerVue from '../../shared/components/OnlineVideoPlayer.vue?raw'

const csp = tauriConf.app.security.csp as Record<string, string>
const sources = (directive: string) => (csp[directive] ?? '').split(/\s+/).filter(Boolean)
const origin = (url: string) => new URL(url).origin

/** Direcciones que el núcleo arma para un campo de `OnlineVideo` (por ejemplo, `embed_url`). */
function builtBy(field: string): string[] {
  const re = new RegExp(`${field}:\\s*(?:Some\\()?format!\\("(https://[^"{]+)`, 'g')
  return [...onlineVideoRs.matchAll(re)].map((m) => origin(m[1]))
}

describe('política de seguridad (CSP) de la aplicación', () => {
  const embedded = [...new Set(builtBy('embed_url'))].sort()
  const thumbnails = [...new Set(builtBy('thumbnail_url'))].sort()
  /** Sitios con los que conversa el reproductor de la pantalla de alumnos (YouTube y Vimeo). */
  const playerOrigins = [...new Set([...playerVue.matchAll(/'(https:\/\/[a-z0-9.-]+)'/g)].map((m) => m[1]))].sort()

  it('la prueba encuentra los reproductores en el código', () => {
    expect(embedded).toEqual(['https://player.vimeo.com', 'https://www.youtube-nocookie.com'])
    expect(playerOrigins).toEqual(embedded)
    expect(thumbnails).toEqual(['https://i.ytimg.com'])
  })

  it('frame-src permite cada reproductor incrustado, y nada más', () => {
    for (const o of embedded) expect(sources('frame-src')).toContain(o)
    // Facebook, TikTok y las demás páginas se ven en la ventana del navegador de la
    // clase, nunca en un marco dentro de las ventanas de la aplicación.
    expect(sources('frame-src').sort()).toEqual(embedded)
  })

  it('las miniaturas y los archivos de video en línea se pueden cargar', () => {
    for (const o of thumbnails) expect(sources('img-src')).toContain(o)
    expect(sources('media-src')).toContain('https:')
    // La foto de la página proyectada llega por el protocolo de la aplicación.
    expect(sources('img-src')).toEqual(expect.arrayContaining(['aula:', 'http://aula.localhost']))
  })

  it('ninguna página ajena puede meter a la aplicación en un marco', () => {
    expect(csp['frame-ancestors']).toBe("'self'")
  })

  it('solo se ejecuta el código de la propia aplicación', () => {
    expect(csp['script-src']).toBe("'self'")
    expect(csp['default-src']).toBe("'self'")
    expect(csp['object-src']).toBe("'none'")
    for (const [name, value] of Object.entries(csp)) {
      if (name === 'style-src') continue
      expect(value, name).not.toContain('unsafe-inline')
      expect(value, name).not.toContain('unsafe-eval')
    }
  })
})
