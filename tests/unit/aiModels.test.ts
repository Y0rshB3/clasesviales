import { describe, expect, it } from 'vitest'
import { recommendedModel } from '../../src/lib/aiModels'

describe('modelo de IA recomendado', () => {
  it('Gemini: el flash estable más nuevo', () => {
    const models = ['gemini-2.0-flash', 'gemini-2.5-flash', 'gemini-2.5-flash-lite', 'gemini-2.5-pro', 'gemini-2.5-flash-preview-tts', 'gemini-2.0-flash-exp']
    expect(recommendedModel('gemini', models)).toBe('gemini-2.5-flash')
  })

  it('Gemini: si no hay flash estable, otro flash común o el primero que no sea especial', () => {
    expect(recommendedModel('gemini', ['gemini-3-flash-001', 'gemini-3-pro'])).toBe('gemini-3-flash-001')
    expect(recommendedModel('gemini', ['gemini-x-image', 'gemini-3-pro'])).toBe('gemini-3-pro')
  })

  it('Ollama: el primero instalado; sin modelos, ninguno', () => {
    expect(recommendedModel('ollama', ['llama3.2:3b', 'qwen2.5:7b'])).toBe('llama3.2:3b')
    expect(recommendedModel('gemini', [])).toBeNull()
  })
})
