// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { describe, expect, it, vi } from 'vitest'
import { createBrowserPreviewSettings } from '../platform/browserAdapter'
import Settings from './Settings'
import { setLang } from '../lib/i18n'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const mocks = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  openExternal: vi.fn(),
}))
vi.mock('../platform', () => ({ desktop: mocks }))

describe('Settings About routing', () => {
  it('routes a legacy updates location to one About entry', async () => {
    setLang('zh')
    mocks.getAppInfo.mockResolvedValue({
      name: 'ContextMD',
      version: '0.1.0-beta.1',
      migrationStatus: '',
      os: 'macos',
      arch: 'aarch64',
    })
    const host = document.createElement('div')
    document.body.append(host)
    const root = createRoot(host)
    await act(async () => {
      root.render(
        <Settings
          settings={createBrowserPreviewSettings()}
          initialSection="updates"
          onClose={vi.fn()}
          onChange={vi.fn()}
        />,
      )
      await Promise.resolve()
    })
    const nav = host.querySelector('nav')
    expect(nav?.textContent).not.toContain('软件更新')
    expect(nav?.querySelector('[aria-current="page"]')?.textContent).toContain('关于 ContextMD')
    expect(host.querySelectorAll('nav button')).toHaveLength(8)
    expect(host.textContent).toContain('v0.1.0-beta.1 · macOS · ARM64')
    expect(mocks.getAppInfo).toHaveBeenCalledOnce()
    expect(mocks.openExternal).not.toHaveBeenCalled()
    act(() => root.unmount())
    host.remove()
  })
})
