import { describe, expect, it } from 'vitest'
import { EditorState } from '@codemirror/state'
import { ensureSyntaxTree } from '@codemirror/language'
import { markdown } from '@codemirror/lang-markdown'
import { GFM } from '@lezer/markdown'
import {
  assertPdfImageCoverage,
  exportRasterViewportHeight,
  rowsBeforeUnsplittableBlock,
} from './editorDomExport'

describe('DOM image export viewport', () => {
  it('never makes a CM6 raster tile taller than the visible WebView', () => {
    expect(exportRasterViewportHeight(900)).toBe(900)
    expect(exportRasterViewportHeight(4_096)).toBe(2_048)
    expect(exportRasterViewportHeight(0)).toBe(1)
  })

  it('ends a raster tile before a rendered block that would cross its boundary', () => {
    expect(
      rowsBeforeUnsplittableBlock(0, 600, 600, [
        { top: 480.4, bottom: 710.2 },
        { top: 900, bottom: 980 },
      ]),
    ).toBe(480)
  })

  it('keeps the normal tile size when blocks fit or cannot fit in one viewport', () => {
    expect(rowsBeforeUnsplittableBlock(0, 600, 600, [{ top: 300, bottom: 500 }])).toBe(600)
    expect(rowsBeforeUnsplittableBlock(0, 600, 600, [{ top: 480, bottom: 1_200 }])).toBe(600)
  })
})

describe('PDF image coverage', () => {
  const state = (doc: string) => {
    const initial = EditorState.create({ doc, extensions: markdown({ extensions: GFM }) })
    expect(ensureSyntaxTree(initial, doc.length, 1000)?.length).toBe(doc.length)
    return initial.update({}).state
  }
  it('requires duplicate image occurrences and resolved Markdown references, not code/table source', () => {
    const document = state(
      '![valid](one.png)\n\n![duplicate](one.png)\n\n![reference][img]\n\n[img]: two.png\n\n`![code](missing.png)`\n\n```md\n![fenced](missing.png)\n```\n\n| text |\n| --- |\n| ![table](table.png) |',
    )
    expect(() =>
      assertPdfImageCoverage(
        document,
        new Map([
          ['one.png', 2],
          ['two.png', 1],
        ]),
      ),
    ).not.toThrow()
    expect(() =>
      assertPdfImageCoverage(
        document,
        new Map([
          ['one.png', 1],
          ['two.png', 1],
        ]),
      ),
    ).toThrow('duplicate')
    expect(() => assertPdfImageCoverage(document, new Map([['one.png', 2]]))).toThrow('reference')
  })
  it('reports a remote image as unavailable without trying to load it', () => {
    expect(() =>
      assertPdfImageCoverage(state('![blocked](https://example.invalid/image.png)'), new Map()),
    ).toThrow('远程图片权限')
  })
})
