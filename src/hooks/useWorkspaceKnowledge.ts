// SPDX-License-Identifier: GPL-3.0-only
import { tf } from '../lib/i18n'
import { knowledgeErrorMessage } from '../lib/knowledgeError'
import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useRef, useState } from 'react'

export interface KnowledgeGrant {
  id: string
  root: string
  gitStatus: string
  gitMode: 'disabled' | 'manual' | 'auto'
  gitExecutable?: string
}
export interface KnowledgeInfo {
  spaces: KnowledgeGrant[]
  versionSpaces?: KnowledgeGrant[]
  configPath: string
  mcpExecutable: string
  mcpAvailable: boolean
  gitExecutableHint?: string
}
export function knowledgePathKey(path: string): string {
  const normalized = path
    .replace(/^\\\\\?\\UNC\\/i, '//')
    .replace(/^\\\\\?\\/, '')
    .replace(/\\/g, '/')
    .replace(/\/$/, '')
  return /^[a-z]:\//i.test(normalized) || normalized.startsWith('//')
    ? normalized.toLowerCase()
    : normalized
}
const declinedKey = 'contextmd.workspace.ordinary.v1'
function choices(): string[] {
  try {
    const data: unknown = JSON.parse(localStorage.getItem(declinedKey) || '[]')
    return Array.isArray(data) ? data.filter((x): x is string => typeof x === 'string') : []
  } catch {
    return []
  }
}
function remember(root: string, ordinary: boolean) {
  try {
    const next = choices().filter((value) => value !== knowledgePathKey(root))
    if (ordinary) next.push(knowledgePathKey(root))
    localStorage.setItem(declinedKey, JSON.stringify(next.slice(-500)))
  } catch {
    /* Native authorization is authoritative, not browser preferences. */
  }
}
export function currentGrant(info: KnowledgeInfo | undefined, root: string | null) {
  if (!root) return undefined
  const key = knowledgePathKey(root)
  return info?.spaces.find((s) => {
    const grant = knowledgePathKey(s.root)
    return key === grant || key.startsWith(grant + '/')
  })
}
export function useWorkspaceKnowledge(root: string | null, enabled: boolean) {
  const [info, setInfo] = useState<KnowledgeInfo>()
  const [checkedRoot, setCheckedRoot] = useState<string | null>(null)
  const [promptRoot, setPromptRoot] = useState<string | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const generation = useRef(0)
  const current = useRef(root)
  current.current = root
  const refresh = useCallback(async () => {
    const n = ++generation.current
    const requestedRoot = current.current
    if (!enabled) return
    try {
      const data = await invoke<KnowledgeInfo>('knowledge_info')
      if (n !== generation.current) return
      setInfo(data)
      setCheckedRoot(requestedRoot)
      setError('')
      if (
        requestedRoot &&
        !currentGrant(data, requestedRoot) &&
        !choices().includes(knowledgePathKey(requestedRoot))
      ) {
        setPromptRoot(requestedRoot)
      } else setPromptRoot(null)
    } catch (reason) {
      if (n === generation.current) {
        setInfo(undefined)
        setCheckedRoot(requestedRoot)
        setError(knowledgeErrorMessage(reason))
      }
    }
  }, [enabled])
  useEffect(() => {
    setPromptRoot(null)
    setCheckedRoot(null)
    void refresh()
    return () => {
      generation.current++
    }
  }, [root, refresh])
  const grant = checkedRoot === root ? currentGrant(info, root) : undefined
  const versionGrant =
    checkedRoot === root && info
      ? currentGrant({ ...info, spaces: info.versionSpaces ?? info.spaces }, root)
      : undefined
  const decline = useCallback(() => {
    if (current.current) remember(current.current, true)
    setPromptRoot(null)
  }, [])
  const initialize = useCallback(async () => {
    const target = current.current
    if (!target || busy || promptRoot !== target || !enabled) return
    setBusy(true)
    setError('')
    try {
      const result = await invoke<{ id: string }>('knowledge_authorize', { root: target })
      remember(target, false)
      setPromptRoot(null)
      await refresh()
      try {
        await invoke('knowledge_rebuild', { id: result.id })
      } catch (reason) {
        setError(
          tf('空间已初始化，但索引重建失败：{error}', { error: knowledgeErrorMessage(reason) }),
        )
      }
    } catch (reason) {
      setError(knowledgeErrorMessage(reason))
    } finally {
      setBusy(false)
    }
  }, [enabled, busy, promptRoot, refresh])
  const requestInitialize = () => {
    if (root && !grant) setPromptRoot(root)
  }
  const revoke = async (selected: KnowledgeGrant) => {
    await invoke('knowledge_revoke', { id: selected.id })
    remember(selected.root, true)
    if (root && currentGrant({ spaces: [selected] } as KnowledgeInfo, root)) remember(root, true)
    await refresh()
  }
  return {
    info,
    grant,
    versionGrant,
    checked: checkedRoot === root,
    promptRoot: promptRoot === root ? promptRoot : null,
    root,
    error,
    busy,
    refresh,
    decline,
    initialize,
    requestInitialize,
    revoke,
  }
}
export type WorkspaceKnowledge = ReturnType<typeof useWorkspaceKnowledge>
