// Genera shared/types/index.ts con todos los tipos exportados por ts-rs.
import { readdirSync, writeFileSync } from 'node:fs'
const dir = new URL('../shared/types/generated/', import.meta.url)
const names = readdirSync(dir).filter((f) => f.endsWith('.ts')).map((f) => f.slice(0, -3)).sort()
const body = names.map((n) => `export type { ${n} } from './generated/${n}'`).join('\n')
writeFileSync(new URL('../shared/types/index.ts', import.meta.url), `// Generado por scripts/gen-types-index.mjs — no editar a mano.\n${body}\n`)
console.log(`${names.length} tipos`)
