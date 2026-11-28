import { describe, expect, it } from 'vitest'
import { addTags, tagKey } from '../../src/lib/tags'

describe('temas de los materiales', () => {
  it('compara sin mayúsculas ni tildes, pero respeta la ñ', () => {
    expect(tagKey('Técnica 1')).toBe(tagKey('TECNICA 1'))
    expect(tagKey('SEÑALES')).toBe(tagKey('señales'))
    expect(tagKey('señales')).not.toBe(tagKey('senales'))
  })
  it('agrega varios separados por comas, sin repetir y con la forma que ya existe', () => {
    expect(addTags(['Señales'], ' #repaso,  técnica   1 , SEÑALES', ['Técnica 1'])).toEqual(['Señales', 'repaso', 'Técnica 1'])
    expect(addTags([], ' , ')).toEqual([])
  })
})
