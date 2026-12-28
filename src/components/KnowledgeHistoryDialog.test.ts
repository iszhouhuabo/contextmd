import { describe, expect, it } from 'vitest'
import { parseHistory, parseDocumentDiff } from '../lib/knowledgeHistory'
describe('version list', () => {
  it('parses commit hashes, time and messages without rendering untrusted markup', () => {
    const commit = 'ab'.repeat(20)
    expect(parseHistory(commit + '\t2026-12-25T12:00:00+08:00\tA\tB\ninvalid')).toEqual([
      { commit, date: '2026-12-25T12:00:00+08:00', message: 'A\tB' },
    ])
    expect(parseHistory('')).toEqual([])
  })
})

describe('visual document diff', () => {
  it('keeps content and line numbers while suppressing metadata', () => {
    const diff = [
      'diff --git a/a.md b/a.md',
      'index abc..def 100644',
      '--- a/a.md',
      '+++ b/a.md',
      '@@ -3,2 +3,3 @@',
      ' unchanged',
      '-old',
      '+new',
      '+++ literal plus signs',
      '\\ No newline at end of file',
    ].join('\n')
    expect(parseDocumentDiff(diff)).toEqual({
      added: 2,
      removed: 1,
      lines: [
        { kind: 'context', text: 'unchanged', before: 3, after: 3 },
        { kind: 'remove', text: 'old', before: 4 },
        { kind: 'add', text: 'new', after: 4 },
        { kind: 'add', text: '++ literal plus signs', after: 5 },
      ],
    })
  })
  it('handles no diff without leaking Git headers', () => {
    expect(parseDocumentDiff('diff --git a/x b/x\nindex a..b')).toEqual({
      added: 0,
      removed: 0,
      lines: [],
    })
  })
})

describe('version origin presentation', () => {
  it('labels only explicit ContextMD operations; legacy and foreign commits stay neutral', async () => {
    const { versionLabel } = await import('../lib/knowledgeHistory')
    const base = { commit: 'ab'.repeat(20), date: '2026-12-26T12:00:00+08:00' }
    for (const [message, label] of [
      ['ContextMD: manual snapshot', '手动保存'],
      ['ContextMD: automatic archive', '自动归档'],
      ['ContextMD: archive before restore', '恢复前归档'],
      ['ContextMD: restore version', '恢复版本'],
      ['ContextMD: archive Markdown changes', '历史版本 · 2'],
      ['AI changed a document', '历史版本 · 2'],
    ]) {
      expect(versionLabel({ ...base, message }, 1)).toBe(label)
    }
  })
})
