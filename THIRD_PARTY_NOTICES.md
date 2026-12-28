# Third-party notices / 第三方声明

ContextMD is distributed under the [GPL-3.0-only license](LICENSE).
The following upstream projects and third-party components retain their
respective copyrights and licenses.

## Upstream projects / 上游项目

### Xiangzi MD

The Markdown editor and desktop application are based on
[Xiangzi MD](https://github.com/AttackingXiang/xiangzi-md) by guoxiangzi / AttackingXiang,
commit `a01f2b1125233f9e3a24f3fbafe14567429631af`, GPL-3.0-only.
ContextMD is an independent derivative with local AI knowledge management,
MCP, search indexing, Git history and its own application branding.

### SilverBullet

[SilverBullet](https://github.com/silverbulletmd/silverbullet),
Copyright 2022, Zef Hemel, MIT. Two CJK script predicates in
`crates/contextmd-core/src/cjk.rs` are adapted from
`server-search/src/fulltext/script.rs`, commit
`1a4e3ad61b2ae696cdb33790a7282b5a30a5e63d`.
The complete [MIT notice](docs/contextmd/upstream-notices/SilverBullet-MIT.md)
is included. No other SilverBullet Server or Desktop source is incorporated.

### Tantivy and notify

Tantivy 0.26.2 is MIT-licensed (copyright 2018 by the project authors);
see the [upstream AUTHORS file](docs/contextmd/upstream-notices/Tantivy-AUTHORS.txt).
notify 8.2.0 is CC0-1.0. The search index dependencies are listed in
[the index license inventory](docs/contextmd/index-license-inventory.csv).

## JavaScript dependencies / JavaScript 依赖

Mermaid 11.16.1, DOMPurify 3.5.0, es-toolkit 1.53.1 and KaTeX 0.18.2
are among the runtime dependencies. DOMPurify is available under MPL-2.0
or Apache-2.0; es-toolkit and KaTeX are MIT-licensed.
KaTeX is also selected for Mermaid through a scoped dependency override.

The KaTeX WOFF2 fonts are licensed separately under the SIL Open Font
License 1.1. The copyright, Reserved Font Names and full SIL OPEN FONT
LICENSE text are included in the [font notice](docs/contextmd/upstream-notices/KaTeX-Fonts-OFL-1.1.txt).

- [npm dependency licenses](docs/contextmd/npm-license-inventory.csv)
- [npm runtime license texts](docs/contextmd/upstream-notices/npm-runtime-licenses.zip)

Build and test tools are listed in the npm lockfile; they are not included
as runtime application modules. To collect runtime notices after `npm ci`,
run `python3 scripts/collect-npm-runtime-licenses.py`.

## Rust dependencies / Rust 依赖

- [Core lockfile license inventory](docs/contextmd/rust-core-lockfile-license-inventory.csv)
- [Desktop lockfile license inventory](docs/contextmd/rust-desktop-lockfile-license-inventory.csv)
- [Windows core dependency notices](docs/contextmd/core-windows-licenses.zip)
- [Windows desktop dependency notices](docs/contextmd/desktop-windows-licenses.zip)
- [macOS ARM64 dependency notices](docs/contextmd/desktop-macos-arm64-licenses.zip)

These archives contain notices collected from the selected dependency graphs,
including applicable exact-version upstream license texts.
The license files and commit provenance for dlopen2 0.8.2, dlopen2_derive 0.4.3,
and libappindicator-sys 0.9.0 are under
[upstream notices](docs/contextmd/upstream-notices/rust-vcs-license-notices/).

Some objc2-family packages lack root license files in their registry archives.
Their exact upstream license texts are included in the macOS ARM64 notice
collection. These texts describe MIT or Zlib/Apache-2.0/MIT license choices
and uncertainty concerning redistribution of material derived from Apple's SDKs.

The inventories describe source dependencies, not the precise contents of a
platform installer. Binary distributions must include the applicable
notices and corresponding source under the relevant licenses. The included
license archives do not establish complete binary redistribution rights.

## External tools and platform components / 外部工具及平台组件

Git and Pandoc are optional, separately installed executables; neither is
distributed as part of ContextMD. The Windows installer depends on an existing
Microsoft WebView2 Runtime. It does not redistribute the full Runtime.
The Tauri Windows executable uses WebView2Loader.dll.

The original upstream icon is replaced with ContextMD artwork under
`branding/`. Application resources and dependencies retain their respective
license notices. The application includes the original GPL license and
third-party notices for offline viewing.

Thank you to the authors and contributors of all these projects.
