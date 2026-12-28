// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useFolderSearch, relativeFolderPath, type FolderSearchState } from './useFolderSearch'
import type { KnowledgeGrant } from './useWorkspaceKnowledge'
const settledAct = (operation: () => void) =>
  act(async () => {
    operation()
    await Promise.resolve()
  })
const mocks = vi.hoisted(() => ({ invoke: vi.fn(), scan: vi.fn(), cancel: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('../platform', () => ({
  desktop: { searchInFolder: mocks.scan, cancelSearch: mocks.cancel },
}))
vi.mock('../lib/platform', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  currentDesktopPlatform: () => 'linux',
}))
const response = {
  items: [
    {
      path: '/demo/需求.md',
      name: '需求.md',
      nameMatches: 0,
      matches: [{ lineNumber: 2, matchIndex: 0, text: '订单' }],
    },
  ],
  scannedFiles: 1,
  totalMatches: 1,
  truncated: false,
  reason: null,
  cancelled: false,
}
const grant: KnowledgeGrant = {
  id: 'space',
  root: '/demo',
  gitMode: 'disabled',
  gitStatus: 'disabled',
}
afterEach(() => {
  document.body.replaceChildren()
  vi.useRealTimers()
  vi.resetAllMocks()
})
describe('unified search', () => {
  it('scopes descendants and rejects sibling paths', () => {
    expect(relativeFolderPath('/demo', '/demo/sub')).toBe('sub')
    expect(relativeFolderPath('/demo', '/demo')).toBe('')
    expect(relativeFolderPath('/demo', '/demo-other')).toBeNull()
    expect(relativeFolderPath('C:/Demo', 'c:/demo/Sub/文件.md')).toBe('Sub/文件.md')
  })
  it('keeps literal results and occurrence counts identical after AI authorization; rejects stale results', async () => {
    vi.useFakeTimers()
    mocks.scan.mockResolvedValue(response)
    mocks.cancel.mockResolvedValue(undefined)
    const host = document.createElement('div')
    document.body.append(host)
    const app = createRoot(host)
    let state!: FolderSearchState
    const noop = () => {}
    function Fixture({ root, space }: { root: string; space?: KnowledgeGrant }) {
      state = useFolderSearch(root, '0', 'all', noop, space)
      return null
    }
    await settledAct(() => app.render(<Fixture root="/demo" />))
    await settledAct(() => state.setQuery('订单'))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300)
    })
    const before = { results: state.results, meta: state.meta }
    expect(before.results[0].name).toBe('需求.md')
    await settledAct(() => app.render(<Fixture root="/demo" space={grant} />))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300)
    })
    expect({ results: state.results, meta: state.meta }).toEqual(before)
    expect(state.documentResults).toBe(false)
    expect(mocks.invoke).not.toHaveBeenCalled()
    expect(mocks.scan).toHaveBeenLastCalledWith('/demo', '订单', 'all')
    await settledAct(() => state.setFilters({ directory: '../outside', tag: '', phrase: false }))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300)
    })
    expect(state.error).not.toBeNull()
    expect(state.results).toEqual([])
    let finish!: (value: unknown) => void
    mocks.scan.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve
        }),
    )
    await settledAct(() => state.setFilters({ directory: '', tag: '', phrase: false }))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300)
    })
    await settledAct(() => app.render(<Fixture root="/demo" />))
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300)
    })
    await settledAct(() => finish({ ...response, items: [] }))
    expect(state.results.map((r) => r.path)).toEqual(['/demo/需求.md'])
    await settledAct(() => app.unmount())
  })
})
