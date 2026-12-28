import {
  Bot,
  FolderOpen,
  FileImage,
  FileType2,
  Files,
  Info,
  Keyboard,
  PanelBottom,
  Palette,
  PenLine,
  X,
} from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { desktop } from '../platform'
import type { AppSettings } from '../types'
import type { AppInfo } from '../platform/contracts'
import Shortcuts from './Shortcuts'
import { getLang, t } from '../lib/i18n'
import AppearanceSection from './settings/AppearanceSection'
import EditorSection from './settings/EditorSection'
import ControlsSection from './settings/ControlsSection'
import FilesSection from './settings/FilesSection'
import AttachmentsSection from './settings/AttachmentsSection'
import PandocSettingsPage from './settings/PandocSettingsPage'
import AboutSection from './settings/AboutSection'
import { useModalFocus } from '../hooks/useModalFocus'
import AISettingsSection from './settings/AISettingsSection'
import WorkspaceSettingsSection from './settings/WorkspaceSettingsSection'
import type { WorkspaceKnowledge } from '../hooks/useWorkspaceKnowledge'

export type SettingsSection =
  | 'appearance'
  | 'editor'
  | 'controls'
  | 'files'
  | 'attachments'
  | 'word'
  | 'shortcuts'
  | 'updates'
  | 'about'
  | 'ai'
  | 'workspace'

interface Props {
  settings: AppSettings
  customCssError?: boolean
  searchFocusEffectCssError?: boolean
  backgroundImageError?: boolean
  saving?: boolean
  saveError?: boolean
  initialSection?: SettingsSection
  /** 当前打开的 Markdown 文档，供 Word/Pandoc 页的论文排版预览使用真实内容；
   * 不是 Markdown 或没有打开文件时为 null。 */
  activeDocument?: { name: string; markdown: string } | null
  knowledge?: WorkspaceKnowledge
  onWorkspaceHistory?: () => void
  onChange: (patch: Partial<AppSettings>) => void
  onClose: () => void
}

export default function Settings({
  settings,
  customCssError = false,
  searchFocusEffectCssError = false,
  backgroundImageError = false,
  saving = false,
  saveError = false,
  initialSection = 'appearance',
  activeDocument = null,
  knowledge,
  onWorkspaceHistory,
  onChange,
  onClose,
}: Props): JSX.Element {
  const en = getLang() === 'en'
  const [section, setSection] = useState<SettingsSection>(
    initialSection === 'updates' ? 'about' : initialSection,
  )
  useEffect(() => {
    setSection(initialSection === 'updates' ? 'about' : initialSection)
  }, [initialSection])
  const contentRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    contentRef.current?.scrollTo({ top: 0 })
  }, [section])
  const [appInfo, setAppInfo] = useState<AppInfo>()
  // Escape 由 useModalFocus 按模态栈分发：嵌套弹窗（例如本地主题管理）开着时
  // 它自己在栈顶，这里不会被触发。
  const dialogRef = useModalFocus<HTMLElement>(true, onClose)

  useEffect(() => {
    void desktop
      .getAppInfo()
      .then(setAppInfo)
      .catch(() => undefined)
  }, [])

  const nav: Array<{
    id: SettingsSection
    label: string
    icon: typeof Palette
  }> = [
    { id: 'appearance', label: en ? 'Appearance' : '外观', icon: Palette },
    { id: 'editor', label: en ? 'Editor' : '编辑器', icon: PenLine },
    { id: 'controls', label: en ? 'Controls' : '控件', icon: PanelBottom },
    { id: 'files', label: en ? 'Files' : '文件', icon: Files },
    ...(knowledge
      ? [
          { id: 'ai' as const, label: en ? 'AI & Knowledge' : 'AI 与知识空间', icon: Bot },
          { id: 'workspace' as const, label: en ? 'Workspace' : '工作区设置', icon: FolderOpen },
        ]
      : []),
    { id: 'attachments', label: en ? 'Images' : '图片与附件', icon: FileImage },
    { id: 'word', label: en ? 'Word / Pandoc' : 'Word / Pandoc', icon: FileType2 },
    { id: 'shortcuts', label: en ? 'Shortcuts' : '快捷键', icon: Keyboard },
    { id: 'about', label: en ? 'About ContextMD' : '关于 ContextMD', icon: Info },
  ]

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <section
        ref={dialogRef}
        className="modal settings-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-title"
        onClick={(event) => event.stopPropagation()}
      >
        <header className="modal-header settings-header">
          <span id="settings-title">{t('设置')}</span>
          <span
            className={`settings-save-state${saveError ? ' is-error' : ''}`}
            role={saveError ? 'alert' : 'status'}
            aria-live="polite"
          >
            {saveError
              ? en
                ? 'Save failed. The last persisted settings were restored.'
                : '保存失败，已恢复上次成功保存的设置。'
              : saving
                ? en
                  ? 'Saving…'
                  : '正在保存…'
                : ''}
          </span>
          <button
            className="icon-btn sm"
            aria-label={en ? 'Close settings' : '关闭设置'}
            onClick={onClose}
          >
            <X size={16} />
          </button>
        </header>

        <div className="settings-layout">
          <nav className="settings-nav" aria-label={en ? 'Settings sections' : '设置分类'}>
            {nav.map((item) => {
              const Icon = item.icon
              return (
                <button
                  key={item.id}
                  className={section === item.id ? 'active' : ''}
                  aria-current={section === item.id ? 'page' : undefined}
                  onClick={() => setSection(item.id)}
                >
                  <Icon size={16} />
                  <span>{item.label}</span>
                </button>
              )
            })}
          </nav>

          <div className="settings-content" ref={contentRef}>
            {section === 'appearance' && (
              <AppearanceSection
                settings={settings}
                onChange={onChange}
                en={en}
                customCssError={customCssError}
                searchFocusEffectCssError={searchFocusEffectCssError}
                backgroundImageError={backgroundImageError}
              />
            )}
            {section === 'editor' && (
              <EditorSection settings={settings} onChange={onChange} en={en} />
            )}
            {section === 'controls' && (
              <ControlsSection settings={settings} onChange={onChange} en={en} />
            )}
            {section === 'ai' && knowledge && <AISettingsSection knowledge={knowledge} />}
            {section === 'workspace' && knowledge && (
              <WorkspaceSettingsSection
                knowledge={knowledge}
                onHistory={onWorkspaceHistory ?? (() => {})}
              />
            )}
            {section === 'files' && (
              <FilesSection settings={settings} onChange={onChange} en={en} />
            )}
            {section === 'attachments' && (
              <AttachmentsSection settings={settings} onChange={onChange} en={en} />
            )}
            {section === 'word' && (
              <PandocSettingsPage
                settings={settings}
                onChange={onChange}
                en={en}
                activeDocument={activeDocument}
              />
            )}
            {section === 'shortcuts' && (
              <Shortcuts
                overrides={settings.shortcuts}
                onChange={(shortcuts) => onChange({ shortcuts })}
              />
            )}
            {section === 'about' && <AboutSection appInfo={appInfo} en={en} />}
          </div>
        </div>
      </section>
    </div>
  )
}
