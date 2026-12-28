// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { describe, expect, it, vi } from 'vitest'
import SearchPanel from './SearchPanel'
import type { FolderSearchState } from '../hooks/useFolderSearch'
vi.mock('../lib/i18n', () => ({ t: (value: string) => value, getLang: () => 'zh' }))

describe('search truncation UI', () => {
  it.each([
    ['file_limit', '扫描 20000 个文件后停止'],
    ['byte_limit', '已达到搜索数据量上限'],
    ['oversized_file', '部分文档超过 5 MiB 搜索上限'],
  ] as const)('shows incomplete results for %s', async (reason, text) => {
    const host = document.createElement('div')
    document.body.append(host)
    const root = createRoot(host)
    const search: FolderSearchState = {
      query: '需求',
      mode: 'all',
      results: [],
      meta: { scannedFiles: 20000, totalMatches: 0, truncated: true, reason },
      loading: false,
      error: null,
      recentQueries: [],
      setQuery: vi.fn(),
      setMode: vi.fn(),
      filters: { directory: '', tag: '', phrase: false },
      setFilters: vi.fn(),
      clear: vi.fn(),
      documentResults: false,
    }
    const noop = () => {}
    await act(async () => {
      root.render(
        <SearchPanel
          search={search}
          onOpenResult={noop}
          onOpenFile={noop}
          onRevealInTree={noop}
          onExit={noop}
        />,
      )
      await Promise.resolve()
    })
    expect(host.querySelector('.search-truncated')?.textContent).toContain(text)
    act(() => root.unmount())
    host.remove()
  })
})
