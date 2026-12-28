import { describe, expect, it } from 'vitest'
import { isBeta, releaseLinks, versionLabel } from './releaseInfo'
import packageInfo from '../../package.json'
import packageLock from '../../package-lock.json'
import tauriConfig from '../../src-tauri/tauri.conf.json'
import desktopToml from '../../src-tauri/Cargo.toml?raw'
import desktopLock from '../../src-tauri/Cargo.lock?raw'
import coreToml from '../../crates/contextmd-core/Cargo.toml?raw'
import coreLock from '../../crates/contextmd-core/Cargo.lock?raw'

describe('release metadata', () => {
  it('keeps the application version and lockfiles aligned', () => {
    const version = '0.1.0-beta.1'
    expect(packageInfo.version).toBe(version)
    expect(packageLock.version).toBe(version)
    expect(packageLock.packages[''].version).toBe(version)
    expect(tauriConfig.version).toBe(version)
    expect(tauriConfig.identifier).toBe('io.contextmd.app')
    expect(desktopToml).toContain('version = "' + version + '"')
    expect(coreToml).toContain('version = "' + version + '"')
    for (const lock of [coreLock, desktopLock]) {
      expect(lock).toContain('name = "contextmd-core"\nversion = "' + version + '"')
    }
    expect(desktopLock).toContain('name = "contextmd-desktop"\nversion = "' + version + '"')
  })

  it('shows version and actual OS/architecture, omits absent and opaque values', () => {
    const info = {
      name: 'ContextMD',
      version: '0.1.0-beta.1',
      migrationStatus: '',
      os: 'macos',
      arch: 'aarch64',
    }
    expect(versionLabel(info)).toBe('v0.1.0-beta.1 · macOS · ARM64')
    expect(isBeta(info)).toBe(true)
    expect(isBeta({ ...info, version: '0.1.0' })).toBe(false)
    expect(versionLabel({ ...info, os: undefined, arch: undefined })).toBe('v0.1.0-beta.1')
    expect(versionLabel(undefined)).toBe('')
    expect(
      versionLabel({ ...info, os: 'unknown', arch: 'unknown', version: 'browser-preview' }),
    ).toBe('')
  })

  it('rejects missing or invalid repository configurations', () => {
    expect(releaseLinks(null)).toBeUndefined()
    expect(
      releaseLinks({ confirmed: false, owner: 'fixture-owner', repository: 'contextmd' }),
    ).toBeUndefined()
    for (const owner of [
      'AttackingXiang',
      'silverbulletmd',
      'bad/owner',
      'https://bad.test',
      '-bad',
    ]) {
      expect(releaseLinks({ confirmed: true, owner, repository: 'contextmd' })).toBeUndefined()
    }
    for (const repository of [
      'xiangzi-md',
      '../contextmd',
      'contextmd.git',
      'contextmd?x=1',
      'unrelated',
    ]) {
      expect(releaseLinks({ confirmed: true, owner: 'fixture-owner', repository })).toBeUndefined()
    }
  })

  it('uses the official ContextMD repository by default', () => {
    expect(releaseLinks()).toEqual({
      source: 'https://github.com/iszhouhuabo/contextmd',
      releases: 'https://github.com/iszhouhuabo/contextmd/releases',
      changelog: 'https://github.com/iszhouhuabo/contextmd/blob/HEAD/CHANGELOG.md',
      guide: 'https://github.com/iszhouhuabo/contextmd/blob/HEAD/docs/contextmd/USER_GUIDE.md',
      issues: 'https://github.com/iszhouhuabo/contextmd/issues',
    })
  })

  it('derives exact links from a valid repository configuration', () => {
    const config = {
      confirmed: true,
      owner: 'fixture-owner',
      repository: 'contextmd',
      issuesEnabled: true,
    }
    const root = 'https://github.com/fixture-owner/contextmd'
    expect(releaseLinks(config)).toEqual({
      source: root,
      releases: root + '/releases',
      changelog: root + '/blob/HEAD/CHANGELOG.md',
      guide: root + '/blob/HEAD/docs/contextmd/USER_GUIDE.md',
      issues: root + '/issues',
    })
    expect(releaseLinks({ ...config, issuesEnabled: false })?.issues).toBeUndefined()
  })
})
