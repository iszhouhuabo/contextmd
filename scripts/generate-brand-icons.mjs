// SPDX-License-Identifier: GPL-3.0-only
// Reproducibly regenerate desktop/mobile asset inventory from the master artwork.
// Only invokes the locked local Tauri CLI. No network or publication.
import { spawnSync } from 'node:child_process'
import process from 'node:process'
import { cpSync, copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const cli = join(root, 'node_modules/@tauri-apps/cli/tauri.js')
const master = join(root, 'branding/contextmd-icon.svg')
const macMaster = join(root, 'branding/contextmd-icon-macos.svg')
const temporary = mkdtempSync(join(tmpdir(), 'contextmd-icons-'))
function run(source, output) {
  const proc = spawnSync(process.execPath, [cli, 'icon', source, '-o', output], {
    cwd: root,
    stdio: 'inherit',
  })
  if (proc.status !== 0 || proc.error) throw proc.error ?? new Error('Tauri icon failed')
}
try {
  const original = readFileSync(master, 'utf8')
  const mac = original.replace('viewBox="0 0 128 128"', 'viewBox="-16 -16 160 160"')
  if (mac === original) throw new Error('Unexpected master geometry; review macOS inset manually')
  writeFileSync(macMaster, mac)
  const normal = join(temporary, 'normal')
  const macOutput = join(temporary, 'mac')
  run(master, normal)
  run(macMaster, macOutput)
  cpSync(normal, join(root, 'src-tauri/icons'), { recursive: true })
  copyFileSync(join(macOutput, 'icon.icns'), join(root, 'src-tauri/icons/icon.icns'))
  copyFileSync(join(root, 'src-tauri/icons/icon.png'), join(root, 'src-tauri/app-icon.png'))
} finally {
  rmSync(temporary, { recursive: true, force: true })
}
