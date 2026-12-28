// @vitest-environment happy-dom
// SPDX-License-Identifier: GPL-3.0-only
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useWorkspaceTreeWatcher } from './useWorkspaceTreeWatcher'
import type { DesktopPort, FileWatchEvent } from '../platform/contracts'

function mount(root: string, refresh: () => Promise<void>) {
  const host = document.createElement('div')
  document.body.append(host)
  const app = createRoot(host)
  function Fixture({ path }: { path: string }) {
    useWorkspaceTreeWatcher(path, refresh)
    return null
  }
  act(() => app.render(<Fixture path={root} />))
  return {
    rerender: (path: string) => act(() => app.render(<Fixture path={path} />)),
    unmount: () => {
      act(() => app.unmount())
      host.remove()
    },
  }
}

const watchPaths = vi.hoisted(() => vi.fn<DesktopPort['watchPaths']>())
vi.mock('../platform', () => ({ desktop: { watchPaths } }))

describe('workspace tree events', () => {
  let fire: (event: FileWatchEvent) => void
  let stop: ReturnType<typeof vi.fn<() => void>>

  beforeEach(() => {
    stop = vi.fn<() => void>()
    watchPaths.mockReset().mockImplementation((_paths, callback) => {
      fire = callback
      return Promise.resolve(stop)
    })
  })

  it('refreshes on external create/rename/delete and ignores Git/outside events', async () => {
    const refresh = vi.fn<() => Promise<void>>().mockResolvedValue(undefined)
    const hook = mount('/notes', refresh)
    expect(watchPaths).toHaveBeenCalledWith(['/notes'], expect.any(Function), {
      recursive: true,
      delayMs: 500,
    })
    await act(() => {
      fire({ paths: ['/notes/.git/index', '/other/private.md'] })
      return Promise.resolve()
    })
    expect(refresh).not.toHaveBeenCalled()
    await act(() => {
      fire({ paths: ['/notes/需求.md'] })
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(1)
    await act(() => {
      fire({ paths: ['/notes/需求.md', '/notes/变更.md'] })
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(2)
    hook.unmount()
    expect(stop).toHaveBeenCalledTimes(1)
    await act(() => {
      fire({ paths: ['/notes/removed.md'] })
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(2)
  })

  it('coalesces concurrent events, stops the old workspace watcher', async () => {
    let done!: () => void
    const refresh = vi
      .fn<() => Promise<void>>()
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve) => {
            done = resolve
          }),
      )
      .mockResolvedValue(undefined)
    const hook = mount('/notes', refresh)
    const oldFire = fire
    await act(() => {
      oldFire({ paths: ['/notes/a.md'] })
      oldFire({ paths: ['/notes/b.md'] })
      oldFire({ paths: ['/notes/c.md'] })
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(1)
    await act(() => {
      done()
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(2)
    hook.rerender('/new')
    await act(() => {
      oldFire({ paths: ['/notes/a.md'] })
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(2)
    await act(() => {
      fire({ paths: ['/new/a.md'] })
      return Promise.resolve()
    })
    expect(refresh).toHaveBeenCalledTimes(3)
    hook.unmount()
  })
})
