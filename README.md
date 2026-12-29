# ContextMD

<img src="src-tauri/icons/128x128.png" width="80" height="80" alt="ContextMD" />

**Markdown for humans. Context for AI.**

A local-first Markdown workspace for AI coding. Keep requirements, technical designs, decisions and test notes in plain Markdown files, and give your coding agents access to the project knowledge they need.

[简体中文](README.zh-CN.md) · [User guide](docs/contextmd/USER_GUIDE.md) · [Changelog](CHANGELOG.md)

![ContextMD on macOS](docs/examples/contextmd-native-macos.png)

## Features

- **Markdown editor:** live editing, tabs, Mermaid, KaTeX, images, full-text search and document export.
- **AI knowledge spaces:** choose which folders your agents can read and edit.
- **Local MCP:** connect OpenCode, Claude Code or Codex without a separate server or account.
- **Fast search:** persistent incremental indexing, Chinese and English keywords, directory filters and matching excerpts.
- **Safe editing:** document version checks detect conflicting changes instead of silently overwriting them.
- **Git history:** optional local snapshots, version history, diffs and document restoration.

Your Markdown files stay on your device. The editor and MCP use the same files, and the MCP server works even when the desktop application is closed.

## Screenshots

A sample project workspace in the Linux desktop app.

![Full-text search across Markdown documents](docs/examples/full-text-search-en.png)

![Git history and changes to Requirements.md](docs/examples/git-history-diff-en.png)

![MCP configuration for Codex](docs/examples/mcp-client-settings-en.png)

## Getting started

ContextMD is in beta (v0.1.0-beta.1). See [GitHub Releases](https://github.com/iszhouhuabo/contextmd/releases) for available downloads, or build from source.

1. Open a folder containing your project documentation.
2. Enable the AI knowledge space if you want your coding agent to access it.
3. Open **Settings → AI & Knowledge**, select your AI client and copy the MCP configuration into its settings.
4. Ask your agent to search or update your project notes.

![ContextMD AI coding workflow](docs/examples/ai-coding-workflow.svg)

The MCP server exposes seven tools: `list_workspaces`, `list_documents`, `search`, `read`, `write`, `patch` and `append`. See the [user guide](docs/contextmd/USER_GUIDE.md) for client-specific configuration and Git history.

Core features work offline. Connected AI tools may send document content to their model provider; check their privacy settings before granting access. See [Privacy](PRIVACY.md).

## Build from source

ContextMD is built with Tauri 2, React, TypeScript and Rust.

Requirements: Node.js 24, npm 10+, a compatible Rust toolchain, Python 3.11+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

| Platform | Requirements |
| --- | --- |
| macOS | macOS 13 or later; Apple Silicon or Intel |
| Windows | x64; WebView2 Runtime installed |
| Linux | x64; WebKitGTK and GTK dependencies |

Git and Pandoc are optional, separately installed tools for version history and Word conversion. Neither Node.js nor Rust is needed to run a packaged app.

```sh
npm ci
npm run build
```

Build a native desktop package with its CLI and MCP executables, for example on Apple Silicon:

```sh
node scripts/build-package.mjs --target aarch64-apple-darwin
```

Other build targets: `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`. These are build targets, not a list of supported installers.

Run the test suites:

```sh
npm run test:run
cargo test --manifest-path crates/contextmd-core/Cargo.toml --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked
python3 scripts/check-release-metadata.py
npx playwright install chromium webkit
npm run test:e2e
```

## Feedback and contributions

Report bugs or suggest features through [GitHub Issues](https://github.com/iszhouhuabo/contextmd/issues). Include the ContextMD version, operating system, and steps to reproduce. Use [Security](SECURITY.md) for vulnerability reporting guidance; do not publish sensitive details in an issue.

Contributions are welcome. Discuss larger changes in an issue first. For code contributions, fork the repository, make a focused change, run the relevant tests, and submit a pull request. Include tests for new behavior or bug fixes.

## License and acknowledgements

ContextMD is licensed under [GPL-3.0-only](LICENSE).

ContextMD is an independent project based on [Xiangzi MD](https://github.com/AttackingXiang/xiangzi-md), by guoxiangzi / AttackingXiang, and includes a small adaptation of [SilverBullet](https://github.com/silverbulletmd/silverbullet), copyright 2022 Zef Hemel (MIT). Thanks to the upstream authors and all open-source contributors.

See [third-party notices](THIRD_PARTY_NOTICES.md) for detailed attribution and license information.
