// Agregar archivos a la biblioteca y completar sus datos (páginas, duración).
import { platform } from '@shared/platform'
import { pageCount } from '@shared/pdf'
import type { Resource } from '@shared/types'
import { api } from '@/services/api'
import { useUi } from '@/stores/ui'
import { fileFilters } from '@/texts/es'

function probeVideo(id: string): Promise<{ duration: number | null; playable: boolean }> {
  return new Promise((resolve) => {
    const v = document.createElement('video')
    const done = (r: { duration: number | null; playable: boolean }) => {
      window.clearTimeout(timer)
      v.removeAttribute('src')
      v.load()
      resolve(r)
    }
    const timer = window.setTimeout(() => done({ duration: null, playable: true }), 8000)
    v.preload = 'metadata'
    v.muted = true
    v.onloadedmetadata = () => done({ duration: Number.isFinite(v.duration) ? v.duration : null, playable: true })
    v.onerror = () => done({ duration: null, playable: false })
    v.src = platform.resourceUrl(id)
  })
}

/** Lee páginas o duración del material recién agregado. */
export async function probe(r: Resource): Promise<Resource> {
  try {
    if (r.kind === 'pdf' && r.pageCount == null) {
      return await api.resources.setMeta(r.id, { pageCount: await pageCount(r.id) })
    }
    if (r.kind === 'video' && r.durationS == null) {
      const p = await probeVideo(r.id)
      return await api.resources.setMeta(r.id, { durationS: p.duration, playable: p.playable })
    }
  } catch {
    /* si no se puede leer, se deja como está */
  }
  return r
}

export function useImport() {
  const ui = useUi()

  async function importPaths(paths: string[], moduleId?: string | null, opts: { quiet?: boolean; forSlides?: boolean } = {}): Promise<Resource[]> {
    if (!paths.length) return []
    const ppt = paths.filter((p) => /\.(pptx?|ppsx?|odp)$/i.test(p))
    const converting = ppt.length
      ? ui.toast(`Convirtiendo ${ppt.length === 1 ? 'la presentación de PowerPoint' : `${ppt.length} presentaciones`} a PDF… puede tardar unos segundos.`, 'info', undefined, 120_000)
      : null
    const results = await ui.attempt(() => api.resources.import(paths, moduleId, opts.forSlides ?? false))
    if (converting !== null) ui.dismiss(converting)
    if (!results) return []
    const ok: Resource[] = []
    for (const r of results) {
      if (r.resource) ok.push(await probe(r.resource))
      else if (r.error) ui.toast(`${r.pathName}: ${r.error}`, 'error', undefined, 9000)
    }
    const unplayable = ok.filter((r) => r.status === 'unplayable')
    const plain = ok.length - results.filter((r) => r.convertedWith).length
    if (plain > 0 && !opts.quiet) {
      const existed = results.filter((r) => r.alreadyExisted).length
      ui.toast(
        `${plain === 1 ? 'Se agregó 1 material' : `Se agregaron ${plain} materiales`}` +
          (existed ? ` (${existed} ya estaba${existed > 1 ? 'n' : ''} en la biblioteca)` : ''),
        'ok',
      )
    }
    for (const r of results.filter((x) => x.convertedWith)) {
      ui.toast(
        `«${r.pathName}» se convirtió con ${r.convertedWith}. Las animaciones y los videos incrustados no se conservan: agregue los videos aparte.`,
        'ok',
        undefined,
        8000,
      )
    }
    for (const u of unplayable) ui.toast(`«${u.title}» no se puede reproducir. Conviértalo a MP4 (H.264).`, 'error', undefined, 9000)
    return ok
  }

  async function pickAndImport(moduleId?: string | null, opts: { quiet?: boolean } = {}): Promise<Resource[]> {
    const paths = await platform.pickFiles(fileFilters.materials, true)
    return importPaths(paths, moduleId, opts)
  }

  return { importPaths, pickAndImport }
}
