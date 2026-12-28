// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import KnowledgeHistoryDialog from './KnowledgeHistoryDialog'

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), confirm: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('../platform', () => ({ desktop: { confirm: mocks.confirm } }))

const recent = 'ab'.repeat(20)
const older = 'cd'.repeat(20)
const path = 'spaces/project-beta/需求.md'
const date = '2026-12-26T12:30:42+08:00'
const grant = { id: 'space', root: '/docs', gitMode: 'auto' as const, gitStatus: 'ready' as const }
afterEach(() => {
  document.body.replaceChildren()
  vi.resetAllMocks()
})
async function mount(isDirty: () => boolean) {
  mocks.invoke.mockImplementation((name: string) => {
    if (name === 'knowledge_history')
      return Promise.resolve(
        recent +
          '\t' +
          date +
          '\tContextMD: manual snapshot\n' +
          older +
          '\t2026-12-25T12:00:00+08:00\tlegacy',
      )
    if (name === 'knowledge_restore_revision') return Promise.resolve('hash')
    if (name === 'knowledge_diff') return Promise.resolve('@@ -1,1 +1,1 @@\n-old\n+new')
    return Promise.resolve(undefined)
  })
  const host = document.createElement('div')
  document.body.append(host)
  const app = createRoot(host)
  const refresh = vi.fn().mockResolvedValue(undefined)
  await act(async () => {
    app.render(
      <KnowledgeHistoryDialog
        grant={grant}
        path={path}
        isDirty={isDirty}
        onClose={() => {}}
        onRefresh={refresh}
      />,
    )
    await Promise.resolve()
  })
  const click = async (name: string) => {
    const button = [...host.querySelectorAll('button')].find((b) => b.textContent?.trim() === name)
    expect(button).toBeDefined()
    await act(async () => {
      button!.click()
      await Promise.resolve()
    })
  }
  return { host, app, click, refresh }
}

describe('history restore interaction', () => {
  it('refuses before confirmation if the editor has unsaved content', async () => {
    const { host, app, click } = await mount(() => true)
    await click('恢复')
    expect(host.textContent).toContain('有未保存的修改')
    expect(mocks.confirm).not.toHaveBeenCalled()
    expect(mocks.invoke).not.toHaveBeenCalledWith('knowledge_restore', expect.anything())
    act(() => app.unmount())
  })
  it('shows path/date and rechecks unsaved editor after async confirmation', async () => {
    let dirty = false
    const { host, app, click } = await mount(() => dirty)
    mocks.confirm.mockImplementation(() => {
      dirty = true
      return Promise.resolve(true)
    })
    await click('恢复')
    expect(mocks.confirm.mock.calls[0][0]).toContain(path)
    expect(mocks.confirm.mock.calls[0][0]).toContain('2026-12-26 12:30:42')
    expect(host.textContent).toContain('有未保存的修改')
    expect(mocks.invoke).not.toHaveBeenCalledWith('knowledge_restore', expect.anything())
    act(() => app.unmount())
  })
  it('supports expanded and restored comparison dimensions, then refreshes successful restore', async () => {
    const { host, app, click, refresh } = await mount(() => false)
    await click('对比')
    await click('展开查看')
    expect(host.querySelector('.contextmd-history-expanded')).not.toBeNull()
    expect(host.textContent).toContain('＋ 1 行')
    await click('还原大小')
    expect(host.querySelector('.contextmd-history-expanded')).toBeNull()
    mocks.confirm.mockResolvedValue(true)
    await click('恢复')
    expect(mocks.invoke).toHaveBeenCalledWith('knowledge_restore', {
      id: 'space',
      path,
      commit: recent,
      expected: 'hash',
    })
    expect(refresh).toHaveBeenCalledOnce()
    act(() => app.unmount())
  })
})
