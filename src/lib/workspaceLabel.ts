// SPDX-License-Identifier: GPL-3.0-only
export function workspaceName(path: string): string {
  return path.replace(/\\/g, '/').split('/').filter(Boolean).at(-1) || path
}
export function workspaceLabels<T extends { root: string; id: string }>(spaces: T[]) {
  const names = spaces.map((space) => workspaceName(space.root))
  return new Map(
    spaces.map((space, index) => {
      const name = names[index]
      const same = spaces.filter((_, i) => names[i] === name)
      if (same.length === 1) return [space.id, name]
      const parts = space.root.replace(/\\/g, '/').split('/').filter(Boolean).slice(0, -1)
      let suffix = parts.join('/')
      for (let count = 1; count <= parts.length; count++) {
        const candidate = parts.slice(-count).join('/')
        if (
          same.filter(
            (item) =>
              item.root
                .replace(/\\/g, '/')
                .split('/')
                .filter(Boolean)
                .slice(0, -1)
                .slice(-count)
                .join('/') === candidate,
          ).length === 1
        ) {
          suffix = candidate
          break
        }
      }
      // Name remains visible first; ordinal guarantees disambiguation even
      // when extremely long common prefixes/suffixes are visually shortened.
      const short = suffix.length > 35 ? suffix.slice(0, 15) + '…' + suffix.slice(-16) : suffix
      return [space.id, name + ' · ' + (same.indexOf(space) + 1) + ' · ' + short]
    }),
  )
}
