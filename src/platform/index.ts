import { browserDesktopAdapter } from './browserAdapter'
import { tauriDesktopAdapter } from './tauriAdapter'

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export const isBrowserPreview = !isTauriRuntime()
export const desktop = isBrowserPreview ? browserDesktopAdapter : tauriDesktopAdapter

export type { DesktopPort, UpdaterPort } from './contracts'
