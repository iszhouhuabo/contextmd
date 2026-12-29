// SPDX-License-Identifier: GPL-3.0-only
import { t } from '../lib/i18n'
import { FolderOpen, Settings2, Sparkles } from 'lucide-react'
import type { WorkspaceKnowledge } from '../hooks/useWorkspaceKnowledge'
import './KnowledgePanel.css'

export default function KnowledgePanel({
  knowledge,
  onOpenSettings,
}: {
  knowledge: WorkspaceKnowledge
  onOpenSettings: () => void
}) {
  if (!knowledge.root) return null
  const enabled = !!knowledge.grant
  return (
    <div className="contextmd-space-status">
      <span className="contextmd-space-label">
        {enabled ? <Sparkles size={14} /> : <FolderOpen size={14} />}
        {enabled ? t('AI 知识空间') : knowledge.checked ? t('普通工作区') : t('检查工作区…')}
      </span>
      {enabled ? (
        <span className="contextmd-active-badge">{t('已启用')}</span>
      ) : (
        knowledge.checked && (
          <button className="contextmd-space-link" onClick={knowledge.requestInitialize}>
            {t('启用 AI')}
          </button>
        )
      )}
      {knowledge.checked && (
        <button
          className="contextmd-space-icon"
          title={t('工作区设置')}
          aria-label={t('工作区设置')}
          onClick={onOpenSettings}
        >
          <Settings2 size={15} />
        </button>
      )}
      {knowledge.busy && (
        <small className="contextmd-space-caption" role="status">
          {t('正在准备知识空间…')}
        </small>
      )}
      {knowledge.error && (
        <small className="contextmd-space-caption" role="alert">
          {t('初始化未完全完成，请在设置中查看。')}
        </small>
      )}
    </div>
  )
}
