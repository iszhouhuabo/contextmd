import { useState, type ReactNode } from 'react'
import { ExternalLink, X } from 'lucide-react'
import { desktop } from '../../platform'
import type { AppInfo } from '../../platform/contracts'
import { isBeta, releaseLinks, UPSTREAM_PROJECT, versionLabel } from '../../lib/releaseInfo'
import licenseText from '../../../LICENSE?raw'
import notices from '../../../THIRD_PARTY_NOTICES.md?raw'
import silverBulletNotice from '../../../docs/contextmd/upstream-notices/SilverBullet-MIT.md?raw'
import katexFontNotice from '../../../docs/contextmd/upstream-notices/KaTeX-Fonts-OFL-1.1.txt?raw'
import appIcon from '../../../src-tauri/icons/icon.png'
import ModalShell from '../ModalShell'
import { SettingsPage } from './primitives'

interface Props {
  appInfo?: AppInfo
  en: boolean
  /** Optional repository configuration; defaults to the project settings. */
  repositoryConfig?: unknown
}

function AboutGroup({ title, children }: { title: string; children: ReactNode }): JSX.Element {
  return (
    <section className="about-group">
      <h3>{title}</h3>
      {children}
    </section>
  )
}

export default function AboutSection({ appInfo, en, repositoryConfig }: Props): JSX.Element {
  const links = releaseLinks(repositoryConfig)
  const [legalOpen, setLegalOpen] = useState<'credits' | 'licenses' | null>(null)
  const [failedLink, setFailedLink] = useState<string | null>(null)
  const [copyStatus, setCopyStatus] = useState<'copied' | 'failed' | null>(null)
  const label = versionLabel(appInfo)

  async function openExternal(url: string) {
    setFailedLink(null)
    setCopyStatus(null)
    try {
      await desktop.openExternal(url)
    } catch {
      setFailedLink(url)
    }
  }

  async function copyAddress() {
    if (!failedLink) return
    try {
      await desktop.writeClipboardText(failedLink)
      setCopyStatus('copied')
    } catch {
      setCopyStatus('failed')
    }
  }

  function externalRow(text: string, url: string): JSX.Element {
    return (
      <div className="settings-row about-row">
        <button
          type="button"
          className="about-link-button about-row-action"
          aria-label={`${text} (${en ? 'opens browser' : '在浏览器打开'})`}
          onClick={() => void openExternal(url)}
        >
          <span>{text}</span>
          <ExternalLink aria-hidden="true" size={13} />
        </button>
      </div>
    )
  }

  function localRow(text: string, section: 'credits' | 'licenses'): JSX.Element {
    return (
      <div className="settings-row about-row">
        <button
          type="button"
          className="about-link-button about-row-action"
          onClick={() => setLegalOpen(section)}
        >
          <span>{text}</span>
          <span aria-hidden="true">›</span>
        </button>
      </div>
    )
  }

  return (
    <>
      <SettingsPage title={en ? 'About ContextMD' : '关于 ContextMD'}>
        <div className="about-hero">
          <img className="about-logo" src={appIcon} alt="" />
          <div className="about-hero-copy">
            <h2>ContextMD {isBeta(appInfo) && <span className="about-beta">Beta</span>}</h2>
            {label && <p className="about-version">{label}</p>}
          </div>
        </div>
        <p className="about-tagline">
          {en ? 'Markdown for humans. Context for AI.' : '让人书写 Markdown，让 AI 理解上下文。'}
        </p>
        <p className="about-description">
          {en
            ? 'Keep requirements, technical plans and change logs in local Markdown files. Authorized AI coding tools can search and edit them through MCP.'
            : '用本地 Markdown 文档管理需求、技术方案和变更记录。授权后，AI 编程工具可通过 MCP 检索和修改文档。'}
        </p>
        <p className="about-description">
          {en
            ? 'ContextMD does not automatically upload documents. Review the data settings of connected AI tools.'
            : 'ContextMD 不会自动上传文档。请检查所接入 AI 工具的数据处理设置。'}
        </p>
        <AboutGroup title={en ? 'Software updates' : '版本更新'}>
          <p className="about-description">{en ? 'Updates are manual.' : '更新采用手动方式。'}</p>
          {links && (
            <>
              {externalRow(en ? 'View releases' : '查看发布版本', links.releases)}
              {externalRow(en ? 'Changelog' : '更新记录', links.changelog)}
            </>
          )}
        </AboutGroup>
        {links && (
          <AboutGroup title={en ? 'Community & support' : '社区与支持'}>
            {externalRow(en ? 'Source code' : '项目源码', links.source)}
            {externalRow(en ? 'User guide' : '使用指南', links.guide)}
            {links.issues && externalRow(en ? 'Report an issue' : '反馈问题', links.issues)}
          </AboutGroup>
        )}
        <AboutGroup title={en ? 'Open-source licenses' : '开源许可'}>
          <p className="about-description">
            {en
              ? 'ContextMD is an independent fork of Xiangzi MD. Thank you to the upstream projects and contributors.'
              : 'ContextMD 基于 Xiangzi MD 独立开发，感谢上游项目及所有贡献者。'}
          </p>
          {localRow(en ? 'Credits' : '开源致谢', 'credits')}
          {localRow(en ? 'License and notices' : '许可证及第三方声明', 'licenses')}
          {externalRow(en ? 'Upstream project' : '上游项目', UPSTREAM_PROJECT)}
        </AboutGroup>
      </SettingsPage>
      {failedLink && (
        <ModalShell
          className="modal about-failure-modal"
          backdropClassName="license-backdrop"
          labelledBy="link-error-title"
          onEscape={() => setFailedLink(null)}
          onBackdrop={() => setFailedLink(null)}
        >
          <header className="modal-header">
            <span id="link-error-title">{en ? 'Link could not be opened' : '无法打开链接'}</span>
            <button
              className="icon-btn sm"
              aria-label={en ? 'Close' : '关闭'}
              onClick={() => setFailedLink(null)}
            >
              <X size={16} />
            </button>
          </header>
          <div className="modal-body about-link-failure" role="alert">
            <p>
              {en
                ? 'Could not open the link. Copy the address and open it in your browser.'
                : '无法打开链接，请复制地址后在浏览器中打开。'}
            </p>
            <input
              type="text"
              aria-label={en ? 'Link address' : '链接地址'}
              value={failedLink}
              readOnly
              onFocus={(event) => event.currentTarget.select()}
            />
            <button type="button" className="about-link-button" onClick={() => void copyAddress()}>
              {en ? 'Copy address' : '复制地址'}
            </button>
            {copyStatus && (
              <p role="status">
                {copyStatus === 'copied'
                  ? en
                    ? 'Address copied.'
                    : '地址已复制。'
                  : en
                    ? 'Could not copy automatically. Select the address and copy it manually.'
                    : '未能自动复制，请手动选择并复制地址。'}
              </p>
            )}
          </div>
        </ModalShell>
      )}
      {legalOpen && (
        <ModalShell
          className={
            'modal license-modal' + (legalOpen === 'credits' ? ' about-credits-modal' : '')
          }
          backdropClassName="license-backdrop"
          labelledBy="license-title"
          onEscape={() => setLegalOpen(null)}
          onBackdrop={() => setLegalOpen(null)}
        >
          <header className="modal-header">
            <span id="license-title">
              {legalOpen === 'credits'
                ? en
                  ? 'Credits'
                  : '开源致谢'
                : en
                  ? 'License and notices'
                  : '许可证及第三方声明'}
            </span>
            <button
              className="icon-btn sm"
              aria-label={en ? 'Close' : '关闭'}
              onClick={() => setLegalOpen(null)}
            >
              <X size={16} />
            </button>
          </header>
          <div className="license-content" tabIndex={0}>
            {legalOpen === 'credits' ? (
              <>
                <h2>Xiangzi MD</h2>
                <p>guoxiangzi / AttackingXiang · GPL-3.0-only</p>
                <p>
                  {en
                    ? 'Original Markdown editor and desktop application.'
                    : '原始 Markdown 编辑器及桌面应用。'}
                </p>
                <h2>SilverBullet</h2>
                <p>Copyright 2022 Zef Hemel · MIT</p>
                <p>
                  {en
                    ? 'Two CJK character helpers adapted from the open-source project.'
                    : '两个 CJK 字符判断函数复用自该开源项目。'}
                </p>
                <h2>{en ? 'Other dependencies' : '其他依赖'}</h2>
                <p>
                  {en
                    ? 'See the bundled license and third-party notices for full attribution.'
                    : '完整出处及版权声明请参阅随应用提供的许可证及第三方声明。'}
                </p>
              </>
            ) : (
              <pre>{[notices, silverBulletNotice, katexFontNotice, licenseText].join('\n\n')}</pre>
            )}
          </div>
        </ModalShell>
      )}
    </>
  )
}
