// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { setLang, type Lang } from '../lib/i18n'
import WorkspaceSettingsSection from './settings/WorkspaceSettingsSection'
import KnowledgePanel from './KnowledgePanel'
import KnowledgeInitDialog from './KnowledgeInitDialog'
import AISettingsSection from './settings/AISettingsSection'
import { useWorkspaceKnowledge } from '../hooks/useWorkspaceKnowledge'
const settledAct = (operation: () => void) =>
  act(async () => {
    operation()
    await Promise.resolve()
  })
const mocks = vi.hoisted(() => ({ invoke: vi.fn(), confirm: vi.fn(), writeClipboardText: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('../platform', () => ({
  desktop: { confirm: mocks.confirm, writeClipboardText: mocks.writeClipboardText },
}))
afterEach(() => {
  setLang('zh')
  document.body.replaceChildren()
  localStorage.clear()
  vi.resetAllMocks()
})
describe('unified AI workspace', () => {
  it('declines initialization, remembers ordinary status, then explicitly enables current folder only', async () => {
    let authorized = false
    mocks.invoke.mockImplementation(async (command: string) => {
      await Promise.resolve()
      if (command === 'knowledge_info')
        return {
          spaces: [
            { id: 'other', root: '/other', gitStatus: 'disabled', gitMode: 'disabled' },
            ...(authorized
              ? [{ id: 'space-a', root: '/demo', gitStatus: 'disabled', gitMode: 'disabled' }]
              : []),
          ],
          configPath: '/app/config.json',
          mcpExecutable: '/app/contextmd-mcp',
          mcpAvailable: true,
        }
      if (command === 'knowledge_authorize') {
        authorized = true
        return { id: 'space-a' }
      }
      if (command === 'knowledge_rebuild') return {}
      throw new Error(command)
    })
    const host = document.createElement('div')
    document.body.append(host)
    const app = createRoot(host)
    function Fixture({ path, settings = false }: { path: string; settings?: boolean }) {
      const knowledge = useWorkspaceKnowledge(path, true)
      return (
        <>
          <KnowledgePanel knowledge={knowledge} onOpenSettings={vi.fn()} />
          {knowledge.promptRoot && <KnowledgeInitDialog knowledge={knowledge} />}
          {settings && <AISettingsSection knowledge={knowledge} />}
        </>
      )
    }
    const render = async (path: string, settings = false) =>
      await settledAct(() => {
        app.render(<Fixture path={path} settings={settings} />)
      })
    const button = (text: string) =>
      Array.from(host.querySelectorAll('button')).find((b) => b.textContent?.includes(text))!
    await render('/demo')
    expect(host.textContent).toContain('启用 AI 知识空间')
    expect(mocks.invoke).not.toHaveBeenCalledWith('knowledge_authorize', expect.anything())
    await settledAct(() => button('暂不启用').click())
    expect(host.textContent).toContain('普通工作区')
    expect(host.textContent).not.toContain('知识检索与版本历史')
    await render('/other')
    expect(host.textContent).toContain('已启用')
    await render('/demo')
    expect(host.querySelector('[role=dialog]')).toBeNull()
    await settledAct(() => button('启用 AI').click())
    await settledAct(() =>
      (host.querySelector('[role=dialog] .primary-btn') as HTMLButtonElement).click(),
    )
    expect(mocks.invoke).toHaveBeenCalledWith('knowledge_authorize', { root: '/demo' })
    expect(mocks.invoke).toHaveBeenCalledWith('knowledge_rebuild', { id: 'space-a' })
    expect(host.textContent).not.toContain('知识检索与版本历史')
    await render('/demo', true)
    expect(host.textContent).not.toContain('Git 版本管理')
    expect(host.querySelectorAll('.contextmd-setting-current small[title="/demo"]')).toHaveLength(0)
    expect(host.querySelectorAll('.contextmd-grant-list small[title="/demo"]')).toHaveLength(1)
    expect(host.textContent).toContain('客户端连接状态')
    expect(host.textContent).toContain('尚未验证')
    expect(host.textContent).not.toContain('可用（尚未验证客户端连接）')
    expect(host.querySelector('details')?.open).toBe(false)
    expect(host.querySelector('.contextmd-advanced-settings[open]')).toBeNull()
    await settledAct(() => button('复制配置').click())
    expect(JSON.parse(String(mocks.writeClipboardText.mock.calls[0][0]))).toMatchObject({
      mcp: {
        servers: { contextmd: { command: ['/app/contextmd-mcp', '--config', '/app/config.json'] } },
      },
    })
    await settledAct(() => app.unmount())
  })
  it('switches workspace controls and prompts between Chinese and English without authorizing a folder', async () => {
    const grant = { id: 'notes', root: 'Notes', gitMode: 'manual', gitStatus: 'ready' }
    mocks.invoke.mockResolvedValue({ spaces: [grant], mcpAvailable: true })
    const host = document.createElement('div')
    document.body.append(host)
    const app = createRoot(host)
    function Workspace({ folder }: { folder: string }) {
      const knowledge = useWorkspaceKnowledge(folder, true)
      return (
        <>
          <KnowledgePanel knowledge={knowledge} onOpenSettings={vi.fn()} />
          {knowledge.promptRoot && <KnowledgeInitDialog knowledge={knowledge} />}
          <AISettingsSection knowledge={knowledge} />
          <WorkspaceSettingsSection knowledge={knowledge} onHistory={vi.fn()} />
        </>
      )
    }
    const render = async (lang: Lang, folder = 'Notes') => {
      setLang(lang)
      await settledAct(() => app.render(<Workspace folder={folder} />))
    }
    await render('zh')
    expect(host.textContent).toContain('客户端连接状态')
    await render('en')
    expect(host.textContent).toContain('Not verified')
    expect(host.textContent).toContain('Authorized spaces: 1')
    expect(host.textContent).toContain('Repair search index')
    expect(host.textContent).toContain('Workspace history')
    expect(host.innerHTML).not.toMatch(/\p{Script=Han}/u)
    mocks.confirm.mockResolvedValue(false)
    const revoke = host.querySelector<HTMLButtonElement>('.settings-danger-btn')!
    await settledAct(() => revoke.click())
    expect(mocks.confirm).toHaveBeenCalledWith(
      expect.stringContaining('Files, history and local version control will stay intact.'),
      'Revoke access',
      'Revoke',
      'Cancel',
    )
    expect(mocks.invoke).not.toHaveBeenCalledWith('knowledge_revoke', expect.anything())
    await render('en', 'Trail')
    expect(host.textContent).toContain('search, read and edit documents')
    expect(host.querySelector('[role=dialog]')?.textContent).toContain('revoke access at any time')
    await settledAct(() => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    })
    expect(host.querySelector('[role=dialog]')).toBeNull()
    expect(mocks.invoke).not.toHaveBeenCalledWith('knowledge_authorize', expect.anything())
    await render('zh')
    expect(host.textContent).toContain('已授权 1 个空间')
    expect(host.textContent).toContain('工作区历史')
    await settledAct(() => app.unmount())
  })
})
