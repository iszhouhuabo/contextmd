// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { materializeMermaidRasterImages } from './mermaidRasterExport'

describe('Mermaid raster export scope', () => {
  it('leaves unrelated SVGs and the hidden oversized compositor source untouched', async () => {
    const root = document.createElement('div')
    root.innerHTML = `<svg id="unrelated"></svg><div class="xmd-cm-mermaid-content" style="visibility:hidden"><svg id="already-composited"></svg></div>`
    document.body.append(root)
    try {
      await materializeMermaidRasterImages(root, 1)
      expect(root.querySelectorAll('svg')).toHaveLength(2)
    } finally {
      root.remove()
    }
  })

  it('reports an unusable Mermaid preview instead of silently returning a blank diagram', async () => {
    const root = document.createElement('div')
    root.innerHTML = '<div class="xmd-cm-mermaid-content"><svg></svg></div>'
    await expect(materializeMermaidRasterImages(root, 1)).rejects.toThrow('导出 Mermaid 图表失败')
    expect(root.querySelector('svg')).not.toBeNull()
  })
})
