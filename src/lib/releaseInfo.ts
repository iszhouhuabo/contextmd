import releaseConfig from '../../shared/release.json'
import type { AppInfo } from '../platform/contracts'

export const UPSTREAM_PROJECT = 'https://github.com/AttackingXiang/xiangzi-md'

interface GithubConfig {
  confirmed?: unknown
  owner?: unknown
  repository?: unknown
  issuesEnabled?: unknown
}

export interface ReleaseLinks {
  source: string
  releases: string
  changelog: string
  guide: string
  issues?: string
}

/** Derive GitHub links from the configured repository without network requests. */
export function releaseLinks(config: unknown = releaseConfig.github): ReleaseLinks | undefined {
  if (!config || typeof config !== 'object') return undefined
  const { confirmed, owner, repository, issuesEnabled } = config as GithubConfig
  if (
    confirmed !== true ||
    typeof owner !== 'string' ||
    typeof repository !== 'string' ||
    !/^[a-z\d](?:[a-z\d-]{0,37}[a-z\d])?$/i.test(owner) ||
    !/^[a-z\d_.-]{1,100}$/i.test(repository) ||
    repository === '.' ||
    repository === '..' ||
    repository.toLowerCase().endsWith('.git') ||
    owner.toLowerCase() === 'attackingxiang' ||
    owner.toLowerCase() === 'silverbulletmd'
  ) {
    return undefined
  }
  // Reject links to unrelated repositories.
  if (repository.toLowerCase() !== 'contextmd') return undefined
  const source = `https://github.com/${owner}/${repository}`
  return {
    source,
    releases: `${source}/releases`,
    changelog: `${source}/blob/HEAD/CHANGELOG.md`,
    guide: `${source}/blob/HEAD/docs/contextmd/USER_GUIDE.md`,
    ...(issuesEnabled === true ? { issues: `${source}/issues` } : {}),
  }
}

export function versionLabel(info?: AppInfo): string {
  if (!info) return ''
  const os = ({ macos: 'macOS', windows: 'Windows', linux: 'Linux' } as Record<string, string>)[
    info.os ?? ''
  ]
  const arch = (
    { aarch64: 'ARM64', x86_64: 'x64', x86: 'x86', arm: 'ARM' } as Record<string, string>
  )[info.arch ?? '']
  const version = /^\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?$/.test(info.version)
    ? `v${info.version}`
    : undefined
  return [version, os, arch].filter(Boolean).join(' · ')
}

export function isBeta(info?: AppInfo): boolean {
  return /^\d+\.\d+\.\d+-beta(?:[.+-]|$)/i.test(info?.version ?? '')
}
