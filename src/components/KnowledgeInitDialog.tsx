// SPDX-License-Identifier: GPL-3.0-only
import { t } from '../lib/i18n'
import { FolderOpen, Sparkles } from 'lucide-react'
import { useModalFocus } from '../hooks/useModalFocus'
import type { WorkspaceKnowledge } from '../hooks/useWorkspaceKnowledge'
import './KnowledgePanel.css'
export default function KnowledgeInitDialog({ knowledge }: { knowledge: WorkspaceKnowledge }) {
  const ref = useModalFocus<HTMLDivElement>(true, () => {
    if (!knowledge.busy) knowledge.decline()
  })
  return (
    <div className="modal-backdrop">
      <div
        className="modal knowledge-init-dialog"
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-labelledby="knowledge-init-title"
      >
        <div className="knowledge-init-heading">
          <span className="knowledge-init-icon">
            <Sparkles size={23} />
          </span>
          <div>
            <h2 id="knowledge-init-title">{t('启用 AI 知识空间？')}</h2>
            <p>{t('允许本地 AI 工具检索、读取和修改此文件夹中的文档。')}</p>
          </div>
        </div>
        <div className="knowledge-init-path">
          <FolderOpen size={16} />
          <span title={knowledge.promptRoot ?? ''}>{knowledge.promptRoot}</span>
        </div>
        <p className="knowledge-init-privacy">
          {t('文件仍保存在本地，不会由 ContextMD 自动上传。你可以随时撤销授权。')}
        </p>
        {knowledge.error && (
          <p role="alert" className="settings-error">
            {knowledge.error}
          </p>
        )}
        <div className="knowledge-init-actions">
          <button className="secondary-btn" disabled={knowledge.busy} onClick={knowledge.decline}>
            {t('暂不启用')}
          </button>
          <button
            className="primary-btn"
            disabled={knowledge.busy}
            onClick={() => void knowledge.initialize()}
          >
            {knowledge.busy ? t('正在启用…') : t('启用 AI')}
          </button>
        </div>
      </div>
    </div>
  )
}
