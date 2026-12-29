// SPDX-License-Identifier: GPL-3.0-only
import { t, tf } from './i18n'
export interface Version {
  commit: string
  date: string
  message: string
}
export function parseHistory(text: string): Version[] {
  return text.split('\n').flatMap((line) => {
    const [commit, date, ...message] = line.split('\t')
    return /^[a-f0-9]{40}$/.test(commit) ? [{ commit, date, message: message.join('\t') }] : []
  })
}

export type DiffLine = {
  kind: 'add' | 'remove' | 'context'
  text: string
  before?: number
  after?: number
}
export function parseDocumentDiff(text: string) {
  const lines: DiffLine[] = []
  let before = 0
  let after = 0
  let inHunk = false
  let added = 0
  let removed = 0
  for (const line of text.split('\n')) {
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line)
    if (hunk) {
      before = Number(hunk[1])
      after = Number(hunk[2])
      inHunk = true
      continue
    }
    if (!inHunk) continue
    // The first character is unified-diff markup, not the document text.
    if (line.startsWith('+')) {
      lines.push({ kind: 'add', text: line.slice(1), after: after++ })
      added++
    } else if (line.startsWith('-')) {
      lines.push({ kind: 'remove', text: line.slice(1), before: before++ })
      removed++
    } else if (line.startsWith(' '))
      lines.push({ kind: 'context', text: line.slice(1), before: before++, after: after++ })
    // No-newline markers and other raw metadata never appear in the preview.
  }
  return { lines, added, removed }
}

/** Explicit ContextMD snapshot subjects describe the operation, never authorship.
 * Legacy / external Git commits deliberately keep the neutral version label.
 */
export function versionLabel(version: Version, index: number): string {
  switch (version.message) {
    case 'ContextMD: manual snapshot':
      return t('手动保存')
    case 'ContextMD: automatic archive':
      return t('自动归档')
    case 'ContextMD: archive before restore':
      return t('恢复前归档')
    case 'ContextMD: restore version':
      return t('恢复版本')
    default:
      return index === 0 ? t('最新版本') : tf('历史版本 · {number}', { number: String(index + 1) })
  }
}

export function versionDate(version: Version): string {
  return version.date.replace('T', ' ').slice(0, 19)
}
