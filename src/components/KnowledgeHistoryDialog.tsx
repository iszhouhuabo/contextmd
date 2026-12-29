// SPDX-License-Identifier: GPL-3.0-only
import { getLang, t, tf } from '../lib/i18n'
import { knowledgeErrorMessage } from '../lib/knowledgeError'
import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
import { History, Maximize2, Minimize2, X } from 'lucide-react'
import { desktop } from '../platform'
import type { KnowledgeGrant } from '../hooks/useWorkspaceKnowledge'
import ModalShell from './ModalShell'
import {
  parseHistory,
  parseDocumentDiff,
  versionLabel,
  versionDate,
  type Version,
} from '../lib/knowledgeHistory'
import './KnowledgePanel.css'

export default function KnowledgeHistoryDialog({
  grant,
  path,
  isDirty,
  onClose,
  onRefresh,
}: {
  grant: KnowledgeGrant
  path: string | null
  isDirty: () => boolean
  onClose: () => void
  onRefresh: () => Promise<void>
}) {
  const [versions, setVersions] = useState<Version[]>([])
  const [detail, setDetail] = useState<{ title: string; text: string; kind: 'document' | 'diff' }>()
  const [busy, setBusy] = useState(true)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [reload, setReload] = useState(0)
  const [expanded, setExpanded] = useState(false)
  const report = (reason: unknown) => setError(knowledgeErrorMessage(reason))
  useEffect(() => {
    let current = true
    setBusy(true)
    setDetail(undefined)
    setExpanded(false)
    setError('')
    void invoke<string>('knowledge_history', { id: grant.id, path })
      .then((text) => {
        if (current) setVersions(parseHistory(text))
      })
      .catch((reason) => {
        if (current) report(reason)
      })
      .finally(() => {
        if (current) setBusy(false)
      })
    return () => {
      current = false
    }
  }, [grant.id, path, reload])
  async function action(task: () => Promise<void>) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      await task()
    } catch (reason) {
      report(reason)
    } finally {
      setBusy(false)
    }
  }
  async function restore(version: Version) {
    if (isDirty()) throw new Error(t('此文档有未保存的修改，请先保存再恢复。'))
    const expected = await invoke<string | null>('knowledge_restore_revision', {
      id: grant.id,
      path,
    })
    if (
      !(await desktop.confirm(
        tf('将「{path}」恢复至 {date} 的内容？当前已保存内容会先归档，恢复后生成新的版本。', {
          path: path ?? '',
          date: versionDate(version),
        }),
        t('恢复历史版本'),
        getLang() === 'en' ? 'Restore' : '恢复',
        t('取消'),
      ))
    )
      return
    if (isDirty()) throw new Error(t('此文档有未保存的修改，请先保存再恢复。'))
    await invoke('knowledge_restore', { id: grant.id, path, commit: version.commit, expected })
    setNotice(t('已恢复，并保留恢复前的版本。'))
    await onRefresh()
    setReload((n) => n + 1)
  }
  return (
    <ModalShell
      className={'modal contextmd-history-dialog' + (expanded ? ' contextmd-history-expanded' : '')}
      labelledBy="knowledge-history-title"
      onEscape={busy ? undefined : onClose}
    >
      <header className="modal-header">
        <span id="knowledge-history-title">
          <History size={16} /> {t('版本历史')}
        </span>
        <button
          className="icon-btn sm"
          disabled={busy}
          aria-label={t('关闭版本历史')}
          onClick={onClose}
        >
          <X size={16} />
        </button>
      </header>
      <div className="contextmd-history-content">
        <p className="contextmd-history-path" title={path ?? grant.root}>
          {path ?? t('整个工作区')}
        </p>
        {error && (
          <p role="alert" className="settings-error">
            {error}
          </p>
        )}
        {notice && <p role="status">{notice}</p>}
        {busy && <p role="status">{t('正在读取或保存版本…')}</p>}
        {!busy && !error && !versions.length && <p>{t('还没有历史版本。')}</p>}
        <div className="contextmd-history-list">
          {versions.map((v, i) => (
            <article key={v.commit}>
              <div>
                <strong>{versionLabel(v, i)}</strong>
                <small>{versionDate(v)}</small>
              </div>
              {path && (
                <div className="contextmd-history-actions">
                  <button
                    className="secondary-btn"
                    disabled={busy}
                    onClick={() =>
                      void action(async () => {
                        setDetail({
                          title: tf('文档版本 · {date}', { date: versionDate(v) }),
                          kind: 'document',
                          text: await invoke<string>('knowledge_version', {
                            id: grant.id,
                            path,
                            commit: v.commit,
                          }),
                        })
                      })
                    }
                  >
                    {t('查看')}
                  </button>
                  {versions[i + 1] && (
                    <button
                      className="secondary-btn"
                      disabled={busy}
                      onClick={() =>
                        void action(async () => {
                          setDetail({
                            title: t('与前一版本对比'),
                            kind: 'diff',
                            text: await invoke<string>('knowledge_diff', {
                              id: grant.id,
                              path,
                              old: versions[i + 1].commit,
                              new: v.commit,
                            }),
                          })
                        })
                      }
                    >
                      {t('对比')}
                    </button>
                  )}
                  {grant.gitMode === 'auto' && (
                    <button
                      className="secondary-btn"
                      disabled={busy}
                      onClick={() => void action(() => restore(v))}
                    >
                      {getLang() === 'en' ? 'Restore' : '恢复'}
                    </button>
                  )}
                </div>
              )}
            </article>
          ))}
        </div>
        {detail && (
          <section className="contextmd-history-preview">
            <div className="contextmd-history-preview-heading">
              <h3>{detail.title}</h3>
              <button
                type="button"
                className="secondary-btn"
                aria-expanded={expanded}
                onClick={() => setExpanded((value) => !value)}
              >
                {expanded ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
                {expanded ? t('还原大小') : t('展开查看')}
              </button>
            </div>
            {detail.kind === 'diff' ? (
              <DocumentDiff text={detail.text} />
            ) : (
              <pre>{detail.text}</pre>
            )}
          </section>
        )}
      </div>
    </ModalShell>
  )
}

function DocumentDiff({ text }: { text: string }) {
  const { lines, added, removed } = parseDocumentDiff(text)
  if (!lines.length) return <p className="settings-hint">{t('没有可显示的文本行差异。')}</p>
  return (
    <div className="contextmd-diff" aria-label={t('文档差异')}>
      <div className="contextmd-diff-summary">
        <span className="diff-add">＋ {lineCount(added)}</span>
        <span className="diff-remove">－ {lineCount(removed)}</span>
      </div>
      <div className="contextmd-diff-lines" tabIndex={0}>
        {lines.map((line, i) => (
          <div key={i} className={'contextmd-diff-line diff-' + line.kind}>
            <span className="diff-number">{line.before ?? ''}</span>
            <span className="diff-number">{line.after ?? ''}</span>
            <span
              aria-label={
                line.kind === 'add'
                  ? t('新增')
                  : line.kind === 'remove'
                    ? getLang() === 'en'
                      ? 'Removed'
                      : '删除'
                    : t('上下文')
              }
            >
              {line.kind === 'add' ? '+' : line.kind === 'remove' ? '−' : ' '}
            </span>
            <code>{line.text || ' '}</code>
          </div>
        ))}
      </div>
    </div>
  )
}

function lineCount(count: number) {
  return count === 1 ? t('1 行') : tf('{count} 行', { count: String(count) })
}
