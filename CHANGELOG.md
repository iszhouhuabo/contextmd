# Changelog / 更新记录

## v0.1.0-beta.1

First beta / 首个 Beta 版本

### Features / 功能

- Local-first Markdown editing with tabs, Mermaid, KaTeX, search and export.
- Folder-scoped AI knowledge spaces with local MCP access.
- Persistent incremental search across Chinese and English documents.
- Revision-checked document updates and conflict detection.
- Optional local Git history, snapshots, diffs and document restoration.
- Local CLI and seven MCP tools for listing, searching, reading and editing documents.
- Refined workspace and settings interface.

- 本地 Markdown 编辑、多标签、Mermaid、KaTeX、搜索和导出。
- 按目录授权的 AI 知识空间及本地 MCP 接入。
- 持久化增量索引，支持中英文检索。
- 文档版本校验与修改冲突检测。
- 可选本地 Git 历史、快照、差异对比及版本恢复。
- 本地 CLI 和七个 MCP 工具，支持列表、检索、读取和修改文档。
- 优化工作区和设置界面。

### Security and privacy / 安全与隐私

- Explicit AI folder authorization and revocation.
- Update DOMPurify, es-toolkit, KaTeX and selected Rust dependencies. See [third-party notices](THIRD_PARTY_NOTICES.md) for dependency details.
- Remote images are off by default. No background update checks or automatic document uploads.

- AI 目录访问权限需主动授予，并可随时撤销。
- 更新 DOMPurify、es-toolkit、KaTeX 及部分 Rust 依赖，详情见[第三方声明](THIRD_PARTY_NOTICES.md)。
- 默认关闭远程图片，不在后台检查更新或自动上传文档。

### Requirements / 使用条件

- Windows requires WebView2 Runtime. Git and Pandoc are optional external tools.
- Beta users should back up important documents before use.
- Windows 需要 WebView2 Runtime。Git 和 Pandoc 为可选外部工具。
- Beta 版本使用前建议备份重要文档。
