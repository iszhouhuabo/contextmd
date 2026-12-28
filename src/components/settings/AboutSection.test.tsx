// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import AboutSection from './AboutSection'
import type { AppInfo } from '../../platform/contracts'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const desktop = vi.hoisted(() => ({ openExternal: vi.fn(), writeClipboardText: vi.fn() }))
vi.mock('../../platform', () => ({ desktop }))

const info: AppInfo = {
  name: 'ContextMD',
  version: '0.1.0-beta.1',
  migrationStatus: '',
  os: 'linux',
  arch: 'x86_64',
}
const config = {
  confirmed: true,
  owner: 'fixture-owner',
  repository: 'contextmd',
  issuesEnabled: true,
}
let host: HTMLDivElement
let root: Root
beforeEach(() => {
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  desktop.openExternal.mockReset().mockResolvedValue(undefined)
  desktop.writeClipboardText.mockReset().mockResolvedValue(undefined)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
})

function render(en: boolean, appInfo: AppInfo = info, repositoryConfig?: unknown) {
  act(() =>
    root.render(<AboutSection en={en} appInfo={appInfo} repositoryConfig={repositoryConfig} />),
  )
}
function button(text: string): HTMLButtonElement {
  const found = Array.from(host.querySelectorAll<HTMLButtonElement>('button')).find((el) =>
    el.textContent?.includes(text),
  )
  if (!found) throw new Error('Button not found: ' + text)
  return found
}
async function click(text: string) {
  await act(async () => {
    button(text).click()
    await Promise.resolve()
  })
}

describe('About and manual updates', () => {
  it('renders Chinese unconfigured state and local credits without opening browser', async () => {
    render(false, info, null)
    expect(host.textContent).toContain('v0.1.0-beta.1 · Linux · x64')
    expect(host.textContent).toContain('Beta')
    expect(host.textContent).toContain('更新采用手动方式。')
    expect(host.textContent).not.toContain('查看发布版本')
    expect(host.textContent).not.toContain('反馈问题')
    expect(desktop.openExternal).not.toHaveBeenCalled()
    const credits = button('开源致谢')
    credits.focus()
    await click('开源致谢')
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain('Zef Hemel')
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain('GPL-3.0-only')
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      await Promise.resolve()
    })
    expect(host.querySelector('[role="dialog"]')).toBeNull()
    expect(document.activeElement).toBe(credits)
    await click('许可证及第三方声明')
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain(
      'GNU GENERAL PUBLIC LICENSE',
    )
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain(
      'Permission is hereby granted',
    )
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain(
      'Copyright 2022, Zef Hemel',
    )
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain('SIL OPEN FONT LICENSE')
    expect(host.querySelector('[role="dialog"]')?.textContent).toContain('Design Science, Inc.')
    expect(desktop.openExternal).not.toHaveBeenCalled()
  })

  it('renders exact English copy and hides Beta for stable versions', () => {
    render(true, { ...info, version: '1.0.0' })
    expect(host.textContent).toContain('Updates are manual.')
    expect(host.textContent).toContain('View releases')
    expect(host.textContent).toContain('Report an issue')
    expect(host.querySelector('.about-beta')).toBeNull()
    expect(host.textContent).toContain('v1.0.0 · Linux · x64')
  })

  it('opens the project release link only on click', async () => {
    render(true, info)
    expect(desktop.openExternal).not.toHaveBeenCalled()
    expect(host.textContent).toContain('Community & support')
    expect(host.textContent).toContain('Report an issue')
    await click('View releases')
    expect(desktop.openExternal).toHaveBeenCalledExactlyOnceWith(
      'https://github.com/iszhouhuabo/contextmd/releases',
    )
    expect(host.querySelector('[role="alert"]')).toBeNull()
  })

  it('reports browser-launch failure with copyable exact address', async () => {
    desktop.openExternal.mockRejectedValueOnce(new Error('launch failed'))
    render(false, info, config)
    await click('查看发布版本')
    expect(host.querySelector('[role="alert"]')?.textContent).toContain(
      '无法打开链接，请复制地址后在浏览器中打开。',
    )
    expect(host.querySelector<HTMLInputElement>('input[aria-label="链接地址"]')?.value).toBe(
      'https://github.com/fixture-owner/contextmd/releases',
    )
    await click('复制地址')
    expect(desktop.writeClipboardText).toHaveBeenCalledExactlyOnceWith(
      'https://github.com/fixture-owner/contextmd/releases',
    )
    expect(host.querySelector('[role="status"]')?.textContent).toContain('地址已复制')
  })
  it('hides issue feedback until enabled and keeps upstream link separate', async () => {
    render(true, info, { ...config, issuesEnabled: false })
    expect(host.textContent).not.toContain('Report an issue')
    await click('Upstream project')
    expect(desktop.openExternal).toHaveBeenCalledExactlyOnceWith(
      'https://github.com/AttackingXiang/xiangzi-md',
    )
  })
})
