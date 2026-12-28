// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest'
import {
  exportCssAssetMimeType,
  exportHeadingIds,
  generateExportHTML,
  inlineExportCssAssets,
  preferWoff2FontSources,
} from './generateExportHtml'

import { createFullEditorDom } from './editorDomExport'

vi.mock('./editorDomExport', () => ({ createFullEditorDom: vi.fn() }))

describe('DOM export helpers', () => {
  it('strips only inert CM6 cursor buffers while preserving document images and errors', async () => {
    const root = document.createElement('div')
    root.innerHTML = `
      <img class="cm-widgetBuffer" aria-hidden="true">
      <span class="katex">formula</span>
      <svg aria-label="diagram"><text>Mermaid</text></svg>
      <img alt="real image" src="data:image/png;base64,AAAA">
      <img alt="broken image" src="data:image/png;base64,invalid">
      <img alt="missing source">
      <img class="cm-widgetBuffer" aria-hidden="true" src="invalid">
      <img class="cm-widgetBuffer" aria-hidden="true" srcset="invalid">
      <img class="cm-widgetBuffer" aria-hidden="true" data-xmd-export-src="invalid">
      <img class="cm-widgetBuffer" alt="not hidden">
    `
    vi.mocked(createFullEditorDom).mockResolvedValue(root)

    const html = await generateExportHTML('fixture')
    const parsed = new DOMParser().parseFromString(html, 'text/html')
    expect(parsed.querySelectorAll('img')).toHaveLength(7)
    expect(
      parsed.querySelector(
        'img.cm-widgetBuffer[aria-hidden="true"]:not([src]):not([srcset]):not([data-xmd-export-src])',
      ),
    ).toBeNull()
    expect(parsed.querySelector('[alt="real image"]')?.getAttribute('src')).toBe(
      'data:image/png;base64,AAAA',
    )
    expect(parsed.querySelector('[alt="broken image"]')?.getAttribute('src')).toBe(
      'data:image/png;base64,invalid',
    )
    expect(parsed.querySelector('[alt="missing source"]')).not.toBeNull()
    expect(parsed.querySelector('.katex')?.textContent).toBe('formula')
    expect(parsed.querySelector('svg text')?.textContent).toBe('Mermaid')
  })

  it('uses standalone-safe MIME types for embedded fonts and images', () => {
    expect(exportCssAssetMimeType('/fonts/KaTeX_Main.woff2?v=1')).toBe('font/woff2')
    expect(exportCssAssetMimeType('/images/background.webp')).toBe('image/webp')
  })

  it('matches editor anchor slugs and suffixes duplicates', () => {
    expect(exportHeadingIds(['Hello, World!', 'Hello World', '中文 标题', '!!!'])).toEqual([
      'hello-world',
      'hello-world-1',
      '中文-标题',
      '',
    ])
  })

  it('inlines only same-origin style assets and de-duplicates loads', async () => {
    const load = vi.fn((url: string) =>
      Promise.resolve(`data:font/woff2;base64,${url.endsWith('a.woff2') ? 'A' : 'B'}`),
    )
    const css = [
      '@font-face{src:url("/assets/a.woff2")}',
      '.again{src:url(/assets/a.woff2)}',
      '.external{src:url(https://cdn.example/b.woff2)}',
      '.inline{src:url(data:font/woff2;base64,OK)}',
    ].join('')

    const result = await inlineExportCssAssets(css, 'https://app.local/document', load)

    expect(load).toHaveBeenCalledOnce()
    expect(load).toHaveBeenCalledWith('https://app.local/assets/a.woff2')
    expect(result.match(/data:font\/woff2;base64,A/g)).toHaveLength(2)
    expect(result).toContain('https://cdn.example/b.woff2')
  })

  it('keeps one modern KaTeX font source instead of embedding three formats', () => {
    expect(
      preferWoff2FontSources(
        '@font-face{src:url(a.woff2) format("woff2"),url(a.woff) format("woff"),url(a.ttf) format("truetype");font-family:A}',
      ),
    ).toBe('@font-face{src:url(a.woff2) format("woff2");font-family:A}')
  })
})
