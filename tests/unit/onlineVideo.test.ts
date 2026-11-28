import { describe, expect, it } from 'vitest'
import { linkVideoProvider } from '../../src/lib/onlineVideo'

describe('enlaces de video', () => {
  it('reconoce YouTube, Vimeo y archivos de video (igual que el núcleo)', () => {
    expect(linkVideoProvider('https://www.youtube.com/watch?v=dQw4w9WgXcQ')).toBe('youtube')
    expect(linkVideoProvider('https://youtu.be/dQw4w9WgXcQ?t=90')).toBe('youtube')
    expect(linkVideoProvider('https://www.youtube.com/shorts/dQw4w9WgXcQ')).toBe('youtube')
    expect(linkVideoProvider('https://vimeo.com/76979871')).toBe('vimeo')
    expect(linkVideoProvider('https://ejemplo.org/clase.MP4')).toBe('file')
  })
  it('lo demás no es un video', () => {
    for (const u of ['https://www.youtube.com/@canal', 'https://youtu.be/', 'https://ejemplo.org/ley.pdf', 'javascript:alert(1)', '', null]) {
      expect(linkVideoProvider(u)).toBeNull()
    }
  })
})
