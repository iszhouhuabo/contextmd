import { t } from '../../lib/i18n'
import { knowledgeErrorMessage } from '../../lib/knowledgeError'
import Select from '../Select'
// SPDX-License-Identifier: GPL-3.0-only
import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
import { SettingsPage, SettingsCard, SettingRow } from './primitives'
import { desktop } from '../../platform'
import type { KnowledgeGrant, WorkspaceKnowledge } from '../../hooks/useWorkspaceKnowledge'
import '../KnowledgePanel.css'

export default function WorkspaceSettingsSection({
  knowledge,
  onHistory,
}: {
  knowledge: WorkspaceKnowledge
  onHistory: () => void
}) {
  const selected = knowledge.versionGrant
  const root = selected?.root ?? knowledge.root
  const [mode, setMode] = useState<KnowledgeGrant['gitMode']>('disabled')
  const [git, setGit] = useState('')
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const hint = knowledge.info?.gitExecutableHint
  useEffect(() => {
    setMode(selected?.gitMode ?? 'disabled')
    setGit(selected?.gitExecutable || hint || '')
  }, [root, selected?.id, selected?.gitMode, selected?.gitExecutable, hint])
  const savedMode = selected?.gitMode ?? 'disabled'
  const versionBlocked = ['blocked', 'timeout', 'error', 'unavailable'].includes(
    selected?.gitStatus ?? '',
  )
  const savedGit = selected?.gitExecutable || hint || ''
  const changed = mode !== savedMode || (mode !== 'disabled' && git.trim() !== savedGit)
  const reset = () => {
    setMode(savedMode)
    setGit(savedGit)
    setError('')
    setNotice('')
  }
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
  return (
    <SettingsPage
      title={t('工作区设置')}
      description={selected?.root ?? knowledge.root ?? t('尚未打开文件夹')}
    >
      {!root ? (
        <SettingsCard title={t('版本管理')}>
          <p className="settings-hint">{t('请先打开一个文件夹。')}</p>
        </SettingsCard>
      ) : (
        <>
          <SettingsCard title={t('版本管理')}>
            <p className="settings-hint">
              {t(
                '自动保存文档变更的历史版本，普通工作区也可独立启用；不会授予 AI 权限或远程推送。',
              )}
            </p>
            <div className="settings-row">
              <span className="settings-label">{t('当前状态')}</span>
              <span
                className={
                  savedMode === 'disabled' || versionBlocked
                    ? 'contextmd-neutral-badge'
                    : 'contextmd-active-badge'
                }
              >
                {savedMode === 'disabled'
                  ? t('未启用')
                  : versionBlocked
                    ? t('已配置 · 暂不可用')
                    : savedMode === 'manual'
                      ? t('手动管理')
                      : t('自动保存版本')}
              </span>
            </div>
            <SettingRow label={t('管理方式')}>
              <Select
                value={mode}
                disabled={busy}
                onValueChange={(nextValue) => setMode(nextValue as KnowledgeGrant['gitMode'])}
              >
                <option value="disabled">{t('禁用（默认）')}</option>
                <option value="manual">{t('手动管理')}</option>
                <option value="auto">{t('自动保存版本（30 秒）')}</option>
              </Select>
            </SettingRow>
            {mode !== 'disabled' && (
              <details className="settings-disclosure" open={!git.trim()}>
                <summary>{git.trim() ? t('高级设置') : t('高级设置 · 需要选择 Git')}</summary>
                <SettingRow label={t('Git 执行文件（本机）')}>
                  <input
                    type="text"
                    value={git}
                    onChange={(e) => setGit(e.target.value)}
                    placeholder={t('本机 Git 执行文件绝对路径')}
                  />
                </SettingRow>
              </details>
            )}
            {changed && (
              <p className="contextmd-pending" role="status">
                {t('设置尚未保存')}
              </p>
            )}
            {versionBlocked && (
              <p className="settings-error" role="alert">
                {t('版本管理暂时不可用，请检查本地仓库及高级设置。')}
              </p>
            )}
            <div className="settings-actions">
              {changed && (
                <button className="secondary-btn" disabled={busy} onClick={reset}>
                  {t('取消更改')}
                </button>
              )}
              <button
                className="primary-btn"
                disabled={!changed || busy || (mode !== 'disabled' && !git.trim())}
                onClick={() =>
                  void action(async () => {
                    if (
                      mode === 'auto' &&
                      savedMode !== 'auto' &&
                      !(await desktop.confirm(
                        t(
                          '自动归档仅针对当前工作区的 Markdown，可能初始化独立本地仓库。不会授权 AI 或远程推送。',
                        ),
                        t('自动归档'),
                        t('启用'),
                        t('取消'),
                      ))
                    )
                      return
                    await invoke('knowledge_set_workspace_git', {
                      root,
                      mode,
                      executable: mode === 'disabled' ? null : git.trim(),
                    })
                    await knowledge.refresh()
                    setNotice(t('版本管理设置已保存'))
                  })
                }
              >
                {t('保存设置')}
              </button>
            </div>
          </SettingsCard>

          {selected && selected.gitMode !== 'disabled' && (
            <SettingsCard title={t('版本历史')}>
              <div className="settings-row">
                <span className="settings-label">{t('工作区历史')}</span>
                <button className="secondary-btn" onClick={onHistory}>
                  {t('查看历史')}
                </button>
              </div>
              {selected.gitMode === 'auto' && (
                <div className="settings-row">
                  <span className="settings-row-copy">
                    <span className="settings-label">{t('手动保存快照')}</span>
                    <small>{t('保存已写入磁盘的文档变更。')}</small>
                  </span>
                  <button
                    className="secondary-btn"
                    disabled={busy}
                    onClick={() =>
                      void action(async () => {
                        const commit = await invoke<string | null>('knowledge_snapshot', {
                          id: selected.id,
                        })
                        setNotice(commit ? t('快照已保存') : t('没有新的文档变更'))
                        await knowledge.refresh()
                      })
                    }
                  >
                    {t('保存工作区快照')}
                  </button>
                </div>
              )}
            </SettingsCard>
          )}
        </>
      )}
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
