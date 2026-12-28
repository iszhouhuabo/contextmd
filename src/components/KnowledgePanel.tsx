// SPDX-License-Identifier: GPL-3.0-only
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
        {enabled ? 'AI 知识空间' : knowledge.checked ? '普通工作区' : '检查工作区…'}
      </span>
      {enabled ? (
        <span className="contextmd-active-badge">已启用</span>
      ) : (
        knowledge.checked && (
          <button className="contextmd-space-link" onClick={knowledge.requestInitialize}>
            启用 AI
          </button>
        )
      )}
      {knowledge.checked && (
        <button
          className="contextmd-space-icon"
          title="工作区设置"
          aria-label="工作区设置"
          onClick={onOpenSettings}
        >
          <Settings2 size={15} />
        </button>
      )}
      {knowledge.busy && (
        <small className="contextmd-space-caption" role="status">
          正在准备知识空间…
        </small>
      )}
      {knowledge.error && (
        <small className="contextmd-space-caption" role="alert">
          初始化未完全完成，请在设置中查看。
        </small>
      )}
    </div>
  )
}
