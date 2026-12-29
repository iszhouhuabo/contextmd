import { getLang, t, tf } from '../../lib/i18n'
import { knowledgeErrorMessage } from '../../lib/knowledgeError'
import Select from '../Select'
// SPDX-License-Identifier: GPL-3.0-only
import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
import { Copy } from 'lucide-react'
import { SettingsPage, SettingsCard, SettingRow } from './primitives'
import { desktop } from '../../platform'
import type { WorkspaceKnowledge } from '../../hooks/useWorkspaceKnowledge'
import { workspaceLabels, workspaceName } from '../../lib/workspaceLabel'
import '../KnowledgePanel.css'

export default function AISettingsSection({ knowledge }: { knowledge: WorkspaceKnowledge }) {
  const { info, grant } = knowledge
  const [selectedId, setSelectedId] = useState(grant?.id ?? '')
  const [client, setClient] = useState<'opencode' | 'claude' | 'codex'>('opencode')
  const [busy, setBusy] = useState(false)
  const [diagnostic, setDiagnostic] = useState<{ id: string; text: string }>()
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const selected = info?.spaces.find((s) => s.id === selectedId)
  const labels = workspaceLabels(info?.spaces ?? [])
  useEffect(() => {
    void knowledge.refresh()
  }, [knowledge.refresh])
  useEffect(() => {
    if (!info?.spaces.some((s) => s.id === selectedId))
      setSelectedId(grant?.id ?? info?.spaces[0]?.id ?? '')
  }, [info, selectedId, grant?.id])
  async function action(task: () => Promise<void>) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      await task()
    } catch (reason) {
      setError(knowledgeErrorMessage(reason))
    } finally {
      setBusy(false)
    }
  }
  const args = info ? [info.mcpExecutable, '--config', info.configPath] : []
  const config =
    client === 'opencode'
      ? JSON.stringify(
          { mcp: { servers: { contextmd: { type: 'local', protocol: 'legacy', command: args } } } },
          null,
          2,
        )
      : client === 'claude'
        ? JSON.stringify(
            { mcpServers: { contextmd: { type: 'stdio', command: args[0], args: args.slice(1) } } },
            null,
            2,
          )
        : '[mcp_servers.contextmd]\ncommand = ' +
          JSON.stringify(args[0] ?? 'contextmd-mcp') +
          '\nargs = ' +
          JSON.stringify(args.slice(1))
  return (
    <SettingsPage
      title={t('AI 与知识空间')}
      description={t('管理本地 AI 工具接入和允许访问的知识空间。')}
    >
      <SettingsCard title={t('已授权知识空间')}>
        {!grant && (
          <div className="settings-row contextmd-setting-current">
            <div>
              <strong>{t('当前工作区')}</strong>
              <small title={knowledge.root ?? ''}>{knowledge.root || t('尚未打开文件夹')}</small>
            </div>
            <span className="contextmd-neutral-badge">{t('普通工作区')}</span>
          </div>
        )}
        {knowledge.root && !grant && (
          <button className="secondary-btn" onClick={knowledge.requestInitialize}>
            {t('启用当前工作区')}
          </button>
        )}
        <p className="settings-hint">
          {tf('已授权 {count} 个空间。撤销只移除 AI 权限，文档和本地版本管理保持不变。', {
            count: String(info?.spaces.length ?? 0),
          })}
        </p>
        {info?.spaces.length ? (
          <div className="contextmd-grant-list">
            {info.spaces.map((space) => (
              <div className="settings-row" key={space.id}>
                <div>
                  <strong>{workspaceName(space.root)}</strong>
                  {space.id === grant?.id && (
                    <span className="contextmd-neutral-badge contextmd-current-label">
                      {t('当前工作区')}
                    </span>
                  )}
                  <small title={space.root}>{space.root}</small>
                </div>
                <button
                  className="secondary-btn settings-danger-btn"
                  disabled={busy}
                  onClick={() =>
                    void action(async () => {
                      if (
                        !(await desktop.confirm(
                          t('撤销此空间的 MCP 访问权限？文件、历史及独立版本管理不会改变。'),
                          t('撤销授权'),
                          getLang() === 'en' ? 'Revoke' : '撤销',
                          t('取消'),
                        ))
                      )
                        return
                      await knowledge.revoke(space)
                      setNotice(t('已撤销授权'))
                    })
                  }
                >
                  {getLang() === 'en' ? 'Revoke' : '撤销'}
                </button>
              </div>
            ))}
          </div>
        ) : (
          <p className="contextmd-empty-state">{t('暂无 AI 知识空间')}</p>
        )}
      </SettingsCard>
      <SettingsCard title={t('连接 AI 编程工具')}>
        <p className="settings-hint">
          {t(
            '选择你的 AI 编程工具，复制配置并添加到客户端。仅允许访问上方已授权目录，关闭编辑器后仍可使用。',
          )}
        </p>
        <div className="settings-row contextmd-setting-current">
          <strong>{t('本地服务组件')}</strong>
          <span
            className={info?.mcpAvailable ? 'contextmd-active-badge' : 'contextmd-neutral-badge'}
          >
            {info?.mcpAvailable ? t('已找到') : t('未找到')}
          </span>
        </div>
        <div className="settings-row">
          <span className="settings-label">{t('AI 客户端')}</span>
          <div className="settings-inline contextmd-mcp-controls">
            <Select
              aria-label={t('AI 客户端')}
              value={client}
              onValueChange={(nextValue) => setClient(nextValue as typeof client)}
            >
              <option value="opencode">OpenCode V2</option>
              <option value="claude">Claude Code</option>
              <option value="codex">Codex</option>
            </Select>
            <button
              className="secondary-btn"
              disabled={busy || !info?.mcpAvailable || !info.spaces.length}
              onClick={() =>
                void action(async () => {
                  await desktop.writeClipboardText(config)
                  setNotice(t('配置已复制，请添加到客户端；尚未验证连接。'))
                })
              }
            >
              <Copy size={14} /> {t('复制配置')}
            </button>
          </div>
        </div>
        <div className="settings-row">
          <span className="settings-label">{t('客户端连接状态')}</span>
          <span className="contextmd-neutral-badge">{t('尚未验证')}</span>
        </div>
        {info?.spaces.length ? (
          <details className="settings-disclosure">
            <summary>{t('查看配置内容')}</summary>
            <pre className="contextmd-config-preview">{config}</pre>
          </details>
        ) : (
          <p className="contextmd-empty-state">{t('请先启用至少一个 AI 知识空间。')}</p>
        )}
      </SettingsCard>
      <details className="settings-card contextmd-advanced-settings">
        <summary>{t('高级设置')}</summary>
        <p className="settings-hint">
          {t('知识空间的文档搜索会自动更新。如果 AI 检索结果异常，可在此检查和修复。')}
        </p>
        <SettingRow label={t('知识空间')}>
          <Select
            aria-label={t('管理知识空间')}
            value={selectedId}
            onValueChange={(nextValue) => setSelectedId(nextValue)}
            disabled={!info?.spaces.length}
          >
            <option value="" disabled>
              {t('请选择已授权空间')}
            </option>
            {info?.spaces.map((s) => (
              <option value={s.id} key={s.id} title={s.root}>
                {labels.get(s.id)}
              </option>
            ))}
          </Select>
        </SettingRow>
        {selected && (
          <p className="settings-hint contextmd-selected-path" title={selected.root}>
            {selected.root}
          </p>
        )}
        <div className="settings-actions">
          <button
            className="secondary-btn"
            disabled={!selected || busy}
            onClick={() =>
              void action(async () => {
                if (!selected) return
                const response = await invoke<{
                  result: { indexed_documents: number; freshness: string }
                }>('knowledge_search', {
                  id: selected.id,
                  request: { query: 'contextmd', limit: 1 },
                })
                setDiagnostic({
                  id: selected.id,
                  text: tf('索引可读 · {count} 篇文档；外部修改可能短暂滞后。', {
                    count: String(response.result.indexed_documents),
                  }),
                })
              })
            }
          >
            {t('检查搜索状态')}
          </button>

          <button
            className="secondary-btn"
            disabled={!selected || busy}
            onClick={() =>
              void action(async () => {
                const result = await invoke<{ examined: number; indexed: number }>(
                  'knowledge_rebuild',
                  { id: selected!.id },
                )
                setDiagnostic({
                  id: selected!.id,
                  text: tf('修复完成 · 检查 {count} 篇文档', { count: String(result.examined) }),
                })
                setNotice(t('搜索索引已修复'))
              })
            }
          >
            {t('修复搜索索引')}
          </button>
        </div>
        {diagnostic?.id === selectedId && (
          <p className="settings-hint" role="status">
            {diagnostic.text}
          </p>
        )}
      </details>
      {error && (
        <p role="alert" className="settings-error">
          {error}
        </p>
      )}
      {notice && (
        <p className="settings-status-success" role="status">
          {notice}
        </p>
      )}
    </SettingsPage>
  )
}
