// ¿Este enlace es un video que se puede reproducir dentro de la aplicación?
// (El núcleo decide cómo se incrusta: crates/aula-core/src/online_video.rs.)
export type LinkVideo = 'youtube' | 'vimeo' | 'file'

export function linkVideoProvider(url: string | null | undefined): LinkVideo | null {
  if (!url) return null
  let u: URL
  try {
    u = new URL(url.trim())
  } catch {
    return null
  }
  if (u.protocol !== 'https:' && u.protocol !== 'http:') return null
  const host = u.hostname.toLowerCase().replace(/^www\./, '').replace(/^m\./, '')
  const parts = u.pathname.split('/').filter(Boolean)
  const ytId = (s?: string | null) => !!s && /^[A-Za-z0-9_-]{11}/.test(s) && s.match(/^[A-Za-z0-9_-]+/)![0].length === 11
  if (['youtube.com', 'youtube-nocookie.com', 'music.youtube.com'].includes(host)) {
    if (parts[0] === 'watch' && ytId(u.searchParams.get('v'))) return 'youtube'
    if (['shorts', 'embed', 'live', 'v'].includes(parts[0]) && ytId(parts[1])) return 'youtube'
    return null
  }
  if (host === 'youtu.be') return ytId(parts[0]) ? 'youtube' : null
  if (host === 'vimeo.com' || host === 'player.vimeo.com') return parts.some((p) => /^\d+$/.test(p)) ? 'vimeo' : null
  const ext = parts.at(-1)?.split('.').pop()?.toLowerCase()
  return ext && ['mp4', 'm4v', 'webm', 'ogv', 'ogg', 'mov'].includes(ext) ? 'file' : null
}

export const linkVideoLabel: Record<LinkVideo, string> = {
  youtube: 'Video de YouTube',
  vimeo: 'Video de Vimeo',
  file: 'Video en línea',
}
