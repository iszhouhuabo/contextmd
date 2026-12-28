import { describe, it, expect } from 'vitest'
import { workspaceName, workspaceLabels } from './workspaceLabel'
describe('workspace labels', () => {
  it('shows terminal names and distinguishes duplicated leaf names', () => {
    const spaces = [
      { id: 'a', root: 'C:\\common\\long\\project-beta' },
      { id: 'b', root: '/tmp/long/project-gamma' },
      { id: 'c', root: '/root-A/same/project' },
      { id: 'd', root: '/root-B/same/project' },
    ]
    const labels = workspaceLabels(spaces)
    expect(workspaceName(spaces[0].root)).toBe('project-beta')
    expect(labels.get('a')).toBe('project-beta')
    expect(labels.get('c')).toContain('root-A')
    expect(labels.get('c')).not.toBe(labels.get('d'))
  })
})
