// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { describe, expect, it, vi } from 'vitest'
import WorkspaceSettingsSection from './WorkspaceSettingsSection'
import type { WorkspaceKnowledge } from '../../hooks/useWorkspaceKnowledge'
const settledAct = (operation: () => void) =>
  act(async () => {
    operation()
    await Promise.resolve()
  })
const mocks = vi.hoisted(() => ({ invoke: vi.fn(), confirm: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('../../platform', () => ({ desktop: { confirm: mocks.confirm } }))
describe('workspace version management', () => {
  it('allows ordinary workspace version configuration, shows unsaved, cancel, and explicit save', async () => {
    mocks.confirm.mockResolvedValue(true)
    mocks.invoke.mockResolvedValue({})
    const host = document.createElement('div')
    document.body.append(host)
    const app = createRoot(host)
    const refresh = vi.fn().mockResolvedValue(undefined)
    const knowledge = {
      root: '/ordinary',
      info: { spaces: [], versionSpaces: [], gitExecutableHint: '/usr/bin/git' },
      refresh,
    } as unknown as WorkspaceKnowledge
    await settledAct(() =>
      app.render(<WorkspaceSettingsSection knowledge={knowledge} onHistory={vi.fn()} />),
    )
    const button = (text: string) =>
      Array.from(host.querySelectorAll('button')).find((b) => b.textContent?.includes(text))!
    expect(button('保存设置').disabled).toBe(true)
    await settledAct(() => (host.querySelector('[role=combobox]') as HTMLButtonElement).click())
    const option = () =>
      Array.from(document.querySelectorAll('[role=option]')).find((o) =>
        o.textContent?.includes('自动保存版本'),
      ) as HTMLElement
    await settledAct(() => option().click())
    expect(host.textContent).toContain('设置尚未保存')
    expect(host.textContent).toContain('未启用')
    expect(button('保存设置').disabled).toBe(false)
    await settledAct(() => button('取消更改').click())
    expect(button('保存设置').disabled).toBe(true)
    await settledAct(() => (host.querySelector('[role=combobox]') as HTMLButtonElement).click())
    await settledAct(() => option().click())
    await settledAct(() => button('保存设置').click())
    expect(mocks.invoke).toHaveBeenCalledWith('knowledge_set_workspace_git', {
      root: '/ordinary',
      mode: 'auto',
      executable: '/usr/bin/git',
    })
    expect(mocks.invoke).not.toHaveBeenCalledWith('knowledge_authorize', expect.anything())
    expect(refresh).toHaveBeenCalled()
    await settledAct(() => app.unmount())
    host.remove()
  })
})
