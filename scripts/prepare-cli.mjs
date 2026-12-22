// Builds the CLI and puts it where Tauri expects bundled binaries.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'

const debug = process.argv.includes('--debug')
const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/host: (\S+)/)[1]
const target = process.env.TAURI_ENV_TARGET_TRIPLE || host
const ext = target.includes('windows') ? '.exe' : ''
const triples = target === 'universal-apple-darwin' ? ['aarch64-apple-darwin', 'x86_64-apple-darwin'] : [target]
mkdirSync('src-tauri/binaries', { recursive: true })
for (const t of triples) {
  const args = ['build', '-p', 'tidy-cli', '--target', t]
  if (!debug) args.push('--release')
  execFileSync('cargo', args, { stdio: 'inherit' })
  copyFileSync(`target/${t}/${debug ? 'debug' : 'release'}/tidyctl${ext}`, `src-tauri/binaries/tidyctl-${t}${ext}`)
}
if (triples.length > 1) {
  execFileSync('lipo', ['-create', '-output', `src-tauri/binaries/tidyctl-${target}`, ...triples.map((t) => `src-tauri/binaries/tidyctl-${t}`)])
}
