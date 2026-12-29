# ContextMD

<img src="src-tauri/icons/128x128.png" width="80" height="80" alt="ContextMD" />

**Markdown for humans. Context for AI.** 让人书写 Markdown，让 AI 理解上下文。

面向 AI Coding 的本地优先 Markdown 知识工作区。用普通 Markdown 文件管理需求、技术方案、技术决策和测试记录，让 AI 编程工具随时获取所需的项目上下文。

[English](README.md) · [使用指南](docs/contextmd/USER_GUIDE.md) · [更新记录](CHANGELOG.md)

![ContextMD macOS 界面](docs/examples/contextmd-native-macos.png)

## 核心功能

- **Markdown 编辑：** 实时编辑、多标签、Mermaid、KaTeX、图片、全文搜索和文档导出。
- **AI 知识空间：** 自由选择允许 AI 读取和修改的文档目录。
- **本地 MCP：** 接入 OpenCode、Claude Code、Codex，无需额外部署服务或注册账号。
- **快速检索：** 持久化增量索引、中英文关键词、目录筛选和命中摘要。
- **并发保护：** 文档版本校验，检测修改冲突，避免静默覆盖。
- **Git 版本管理：** 可选的本地快照、版本历史、差异对比与文档恢复。

Markdown 文件始终保存在本地。桌面编辑器与 MCP 共用文档，关闭编辑器后 AI 仍可使用本地 MCP。

## 运行截图

Linux 桌面应用中的示例项目工作区。

![跨 Markdown 文档的全文搜索](docs/examples/full-text-search-zh-cn.png)

![功能需求文档的 Git 历史与版本差异](docs/examples/git-history-diff-zh-cn.png)

![Codex MCP 接入设置](docs/examples/mcp-client-settings-zh-cn.png)

## 快速开始

ContextMD 目前处于 Beta 阶段（v0.1.0-beta.1）。可在 [GitHub Releases](https://github.com/iszhouhuabo/contextmd/releases) 查看可用下载，也可以从源码构建。

1. 打开存放项目文档的文件夹。
2. 如需 AI 访问，启用 AI 知识空间。
3. 打开**设置 → AI 与知识空间**，选择 AI 客户端，复制 MCP 配置到对应工具。
4. 让 AI 检索或更新你的项目文档。

![ContextMD AI Coding 工作流](docs/examples/ai-coding-workflow.zh-CN.svg)

MCP 提供七个工具：`list_workspaces`、`list_documents`、`search`、`read`、`write`、`patch`、`append`。各客户端的配置方法及 Git 版本管理见[使用指南](docs/contextmd/USER_GUIDE.md)。

核心功能支持离线运行。接入的 AI 工具可能将文档发送给其模型服务商，授权前请检查对应隐私设置。详见[隐私说明](PRIVACY.md)。

## 从源码构建

ContextMD 使用 Tauri 2、React、TypeScript 和 Rust。

构建环境：Node.js 24、npm 10+、兼容的 Rust 工具链、Python 3.11+ 及目标平台的 [Tauri 开发依赖](https://v2.tauri.app/start/prerequisites/)。

| 平台 | 前置条件 |
| --- | --- |
| macOS | macOS 13 或更新版本；Apple Silicon 或 Intel |
| Windows | x64；已安装 WebView2 Runtime |
| Linux | x64；WebKitGTK 和 GTK 依赖 |

Git 和 Pandoc 为版本管理及 Word 转换提供可选支持，需单独安装。运行桌面安装包无需 Node.js 或 Rust。

```sh
npm ci
npm run build
```

在对应平台构建包含 CLI 和 MCP 的原生桌面包，例如 Apple Silicon：

```sh
node scripts/build-package.mjs --target aarch64-apple-darwin
```

其他构建目标：`x86_64-apple-darwin`、`x86_64-pc-windows-msvc`、`x86_64-unknown-linux-gnu`。构建目标不代表均已提供安装包。

执行测试：

```sh
npm run test:run
cargo test --manifest-path crates/contextmd-core/Cargo.toml --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked
python3 scripts/check-release-metadata.py
npx playwright install chromium webkit
npm run test:e2e
```

## 反馈与贡献

欢迎通过 [GitHub Issues](https://github.com/iszhouhuabo/contextmd/issues) 提交问题或功能建议，并注明 ContextMD 版本、操作系统与复现步骤。安全漏洞报告请参考[安全说明](SECURITY.md)，不要在公开 Issue 中披露敏感细节。

欢迎参与贡献。较大的变更建议先通过 Issue 讨论；提交代码时，请 Fork 仓库、保持修改聚焦、执行相关测试，再提交 Pull Request。新增行为或缺陷修复请附相应测试。

## 开源许可证与致谢

ContextMD 采用 [GPL-3.0-only](LICENSE) 许可证。

本项目基于 [Xiangzi MD](https://github.com/AttackingXiang/xiangzi-md)（作者 guoxiangzi / AttackingXiang）独立开发，并复用了 [SilverBullet](https://github.com/silverbulletmd/silverbullet) 中的少量代码（Copyright 2022 Zef Hemel，MIT）。感谢上游作者与所有开源贡献者。

完整版权及许可证信息见[第三方声明](THIRD_PARTY_NOTICES.md)。
