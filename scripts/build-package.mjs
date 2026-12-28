// ContextMD native offline package builder. SPDX-License-Identifier: GPL-3.0-only
// Node.js is used only on the build machine; shipped sidecars are native Rust binaries.
import { spawnSync } from 'node:child_process'
import console from 'node:console'
import process from 'node:process'
import { copyFileSync, mkdirSync, existsSync, chmodSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const args = process.argv.slice(2)
const targetIndex = args.indexOf('--target')
const requested = targetIndex >= 0 ? args[targetIndex + 1] : undefined
const allowed = [
  'x86_64-pc-windows-msvc',
  'x86_64-pc-windows-gnu',
  'aarch64-apple-darwin',
  'x86_64-apple-darwin',
  'x86_64-unknown-linux-gnu',
]
const target = requested
if (!target || !allowed.includes(target)) {
  console.error(
    'Specify --target <supported Rust target triple>. For native Windows x64 choose x86_64-pc-windows-msvc.',
  )
  process.exit(2)
}
const known = new Set(['--target', target, '--prepare-only', '--use-prebuilt', '--no-bundle'])
if (args.some((value) => !known.has(value))) throw new Error('Unknown build option')
const windows = target.includes('windows')
const ext = windows ? '.exe' : ''
const profile = 'release'
const manifest = join(root, 'crates/contextmd-core/Cargo.toml')
function run(executable, arguments_) {
  const result = spawnSync(executable, arguments_, {
    cwd: root,
    stdio: 'inherit',
    env: process.env,
  })
  if (result.error || result.status !== 0)
    throw new Error(`Build step failed: ${executable} (${result.status ?? result.error})`)
}
if (!args.includes('--use-prebuilt')) {
  run('cargo', [
    'build',
    '--manifest-path',
    manifest,
    '--locked',
    '--release',
    '--target',
    target,
    '--bins',
  ])
}
const targetDirectory = process.env.CARGO_TARGET_DIR
  ? resolve(root, process.env.CARGO_TARGET_DIR)
  : join(root, 'crates/contextmd-core/target')
const staged = join(root, 'src-tauri/binaries')
mkdirSync(staged, { recursive: true })
for (const name of ['contextmd-mcp', 'contextmd']) {
  const source = join(targetDirectory, target, profile, name + ext)
  if (!existsSync(source))
    throw new Error(`Missing compiled ${name} for ${target}; no packaging performed.`)
  if (windows) {
    const binary = readFileSync(source)
    if (binary.length < 64 || binary.toString('ascii', 0, 2) !== 'MZ')
      throw new Error('Expected Windows PE executable')
    const offset = binary.readUInt32LE(0x3c)
    if (
      offset + 6 > binary.length ||
      binary.toString('ascii', offset, offset + 4) !== 'PE\0\0' ||
      binary.readUInt16LE(offset + 4) !== 0x8664
    ) {
      throw new Error('Expected x86-64 Windows PE executable')
    }
  }
  const destination = join(staged, `${name}-${target}${ext}`)
  copyFileSync(source, destination)
  if (!windows) chmodSync(destination, 0o755)
  console.log(`Staged ${name} for ${target}`)
}
if (!args.includes('--prepare-only')) {
  const tauri = ['build', '--target', target, '--config', 'src-tauri/tauri.package.conf.json']
  if (args.includes('--no-bundle')) tauri.push('--no-bundle')
  // Windows override selects NSIS; Linux Tauri CLI may reject --bundles nsis at argument parsing.
  tauri.push('--no-sign', '--ci', '--', '--locked')
  run(process.execPath, [join(root, 'node_modules/@tauri-apps/cli/tauri.js'), ...tauri])
}
