// SPDX-License-Identifier: GPL-3.0-only
import { hasEnglishTranslation, t, tf } from './i18n'

/** Translate native messages without translating paths or OS error details. */
export function knowledgeErrorMessage(reason: unknown): string {
  const message = String((reason as { message?: string })?.message || reason)
  const prefix = '未授权访问该路径：'
  if (message.startsWith(prefix))
    return tf('未授权访问该路径：{path}', { path: message.slice(prefix.length) })
  for (const context of ['无法解析知识空间目录', '无法解析应用目录']) {
    if (message.startsWith(context + ': ')) return t(context) + message.slice(context.length)
  }
  return hasEnglishTranslation(message) ? t(message) : message
}
