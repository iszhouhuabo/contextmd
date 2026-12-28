// SPDX-License-Identifier: GPL-3.0-only
import { useEffect } from 'react'
import { desktop } from '../platform'
import { documentPathKey, isPathAtOrUnder } from '../lib/pathIdentity'

/** Watch only the already open, picker-authorized workspace. Events are hints,
 * not permission to read any path named by a watcher. The caller refreshes
 * its own authorized tree; upstream focus refresh remains a fallback. */
export function useWorkspaceTreeWatcher(root: string | null, refresh: () => Promise<void>): void {
  useEffect(() => {
    if (!root) return
    let disposed = false
    let stop: (() => void) | undefined
    let running = false
    let pending = false
    const key = documentPathKey(root)
    const onChange = ({ paths }: { paths: string[] }): void => {
      if (disposed) return
      if (
        paths.length &&
        !paths.some((path) => {
          if (!isPathAtOrUnder(path, root)) return false
          const relative = documentPathKey(path).slice(key.length).replace(/^\/+/, '')
          // Git's background archive must not create a tree-refresh loop.
          return !relative.split('/').some((part) => part.toLowerCase() === '.git')
        })
      )
        return
      pending = true
      if (running) return
      running = true
      void (async () => {
        try {
          while (pending && !disposed) {
            pending = false
            await refresh()
          }
        } finally {
          running = false
        }
      })().catch(() => {
        // The refresh reports errors; retain the existing focus/manual fallback.
      })
    }
    void desktop
      .watchPaths([root], onChange, { recursive: true, delayMs: 500 })
      .then((unwatch) => {
        if (disposed) unwatch()
        else stop = unwatch
      })
      .catch(() => {
        // Recursive watch may be unavailable or denied by the platform.
      })
    return () => {
      disposed = true
      stop?.()
    }
  }, [root, refresh])
}
