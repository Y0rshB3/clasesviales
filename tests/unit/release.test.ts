// Antes de publicar: el número de versión es el mismo en todas partes y tiene sus novedades.
import { describe, expect, it } from 'vitest'
import tauriConf from '../../src-tauri/tauri.conf.json'
import pkg from '../../package.json'
import cargoToml from '../../Cargo.toml?raw'
import novedades from '../../docs/NOVEDADES.md?raw'
// @ts-expect-error: módulo de Node sin tipos (scripts/)
import { notesFor } from '../../scripts/release-notes.mjs'

describe('versión para publicar', () => {
  const version = tauriConf.version

  it('el mismo número en la app, la interfaz y el núcleo', () => {
    expect(version).toMatch(/^\d+\.\d+\.\d+$/)
    expect(pkg.version).toBe(version)
    expect(cargoToml).toContain(`version = "${version}"`)
  })

  it('docs/NOVEDADES.md tiene lo que trae esta versión', () => {
    const notes = notesFor(novedades, version) as string
    expect(notes.length).toBeGreaterThan(20)
    expect(notesFor('## 1.2.0\nUno.\n## 1.1.0\nDos.', '1.1.0')).toBe('Dos.')
  })

  it('el actualizador tiene su clave pública y busca en la página de versiones', () => {
    const updater = tauriConf.plugins.updater
    expect(updater.pubkey.length).toBeGreaterThan(40)
    expect(updater.endpoints[0]).toMatch(/^https:\/\/github\.com\/.+\/releases\/latest\/download\/latest\.json$/)
  })
})
