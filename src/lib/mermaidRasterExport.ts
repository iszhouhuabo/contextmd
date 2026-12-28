const DIAGRAM_IMAGE_TIMEOUT_MS = 15_000

async function decodeDiagramImage(image: HTMLImageElement): Promise<void> {
  let timeout: ReturnType<typeof setTimeout> | undefined
  try {
    await Promise.race([
      image.decode(),
      new Promise<never>((_, reject) => {
        timeout = setTimeout(() => reject(new Error('图表图片加载超时')), DIAGRAM_IMAGE_TIMEOUT_MS)
      }),
    ])
    if (!image.naturalWidth || !image.naturalHeight) throw new Error('图表图片尺寸无效')
  } finally {
    if (timeout !== undefined) clearTimeout(timeout)
  }
}

/** html2canvas can silently omit inline SVG in its cloned iframe. Rasterize
 * only the already-sanitized Mermaid preview, preserving measured geometry.
 * Do not modify the live editor, standalone HTML or user-provided SVG images. */
export async function materializeMermaidRasterImages(
  root: ParentNode,
  scale: number,
): Promise<void> {
  const diagrams = Array.from(root.querySelectorAll<SVGSVGElement>('.xmd-cm-mermaid-content > svg'))
  for (const [index, svg] of diagrams.entries()) {
    const doc = svg.ownerDocument
    // The oversized PNG block compositor intentionally hides its source; it
    // already paints that complete snapshot across document tiles.
    if (doc.defaultView?.getComputedStyle(svg).visibility === 'hidden') continue
    try {
      const { width, height } = svg.getBoundingClientRect()
      if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
        throw new Error('图表尺寸无效')
      }
      if (svg.querySelector('foreignObject')) throw new Error('图表包含不支持的 HTML 标签')
      const serialized = svg.cloneNode(true) as SVGSVGElement
      serialized.setAttribute('xmlns', 'http://www.w3.org/2000/svg')
      serialized.setAttribute('width', String(width))
      serialized.setAttribute('height', String(height))
      serialized.style.width = `${width}px`
      serialized.style.height = `${height}px`
      serialized.style.maxWidth = 'none'
      // Reuse Mermaid's embedded styles and local fragment references, just
      // as the oversized block capture uses an inert standalone SVG image.
      const source = doc.createElement('img')
      source.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(serialized))}`
      await decodeDiagramImage(source)
      const canvas = doc.createElement('canvas')
      // Bound intermediate memory, preserving aspect ratio for tall diagrams.
      const rasterScale = Math.min(
        scale,
        16384 / width,
        16384 / height,
        Math.sqrt(64000000 / (width * height)),
      )
      canvas.width = Math.max(1, Math.floor(width * rasterScale))
      canvas.height = Math.max(1, Math.floor(height * rasterScale))
      const context = canvas.getContext('2d')
      if (!context) throw new Error('无法创建图表画布')
      context.drawImage(source, 0, 0, canvas.width, canvas.height)
      const image = doc.createElement('img')
      image.alt = svg.parentElement?.getAttribute('aria-label') || 'Mermaid 图表'
      image.style.cssText = `display:block;width:${width}px;height:${height}px;max-width:none;margin-inline:auto`
      image.src = canvas.toDataURL('image/png')
      canvas.width = 1
      canvas.height = 1
      await decodeDiagramImage(image)
      svg.replaceWith(image)
    } catch (error) {
      throw new Error(
        `导出 Mermaid 图表失败（第 ${index + 1} 个）：${error instanceof Error ? error.message : String(error)}`,
      )
    }
  }
}
