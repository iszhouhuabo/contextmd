// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import Select from './Select'
import { useModalFocus } from '../hooks/useModalFocus'
let host: HTMLDivElement
let app: Root
beforeEach(() => {
  host = document.createElement('div')
  document.body.append(host)
  app = createRoot(host)
})
afterEach(() => {
  act(() => app.unmount())
  document.body.replaceChildren()
})
function Fixture({
  value = 'one',
  disabled = false,
  onValueChange = vi.fn(),
  onClose = vi.fn(),
}: {
  value?: string
  disabled?: boolean
  onValueChange?: (v: string) => void
  onClose?: () => void
}) {
  const modal = useModalFocus<HTMLDivElement>(true, onClose)
  return (
    <div role="dialog" ref={modal}>
      <button>之前</button>
      <Select value={value} disabled={disabled} aria-label="选择" onValueChange={onValueChange}>
        <optgroup label="组一">
          <option value="one">一</option>
          <option value="two" disabled>
            二
          </option>
          <option value="three">三</option>
        </optgroup>
        <option value="last">最后</option>
      </Select>
      <button>之后</button>
    </div>
  )
}
const combo = () => host.querySelector<HTMLButtonElement>('[role=combobox]')!
const options = () => [...document.querySelectorAll<HTMLElement>('[role=option]')]
function key(key: string) {
  act(() => {
    combo().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  })
}
describe('themed Select', () => {
  it('renders grouped options, skips disabled options and commits via keyboard', () => {
    const change = vi.fn()
    act(() => app.render(<Fixture onValueChange={change} />))
    combo().focus()
    key('ArrowDown')
    expect(combo().getAttribute('aria-expanded')).toBe('true')
    expect(options()[0].getAttribute('aria-selected')).toBe('true')
    expect(options()[1].getAttribute('aria-disabled')).toBe('true')
    key('ArrowDown')
    expect(combo().getAttribute('aria-activedescendant')).toBe(options()[2].id)
    key('Enter')
    expect(change).toHaveBeenCalledWith('three')
    expect(document.querySelector('[role=listbox]')).toBeNull()
    expect(document.activeElement).toBe(combo())
  })
  it('supports home/end, Escape closes only the list first, and Tab closes the list', () => {
    const close = vi.fn()
    act(() => app.render(<Fixture onClose={close} />))
    combo().focus()
    key('End')
    expect(combo().getAttribute('aria-activedescendant')).toBe(options().at(-1)?.id)
    key('Home')
    expect(combo().getAttribute('aria-activedescendant')).toBe(options()[0].id)
    key('Escape')
    expect(close).not.toHaveBeenCalled()
    expect(document.querySelector('[role=listbox]')).toBeNull()
    key('Escape')
    expect(close).toHaveBeenCalledTimes(1)
    key('Enter')
    key('Tab')
    expect(document.querySelector('[role=listbox]')).toBeNull()
  })
  it('disabled control never opens, disabled option never commits, enabled pointer option commits', () => {
    const change = vi.fn()
    act(() => app.render(<Fixture disabled onValueChange={change} />))
    expect(combo().disabled).toBe(true)
    key('ArrowDown')
    expect(options()).toHaveLength(0)
    act(() => app.render(<Fixture onValueChange={change} />))
    combo().focus()
    act(() => combo().click())
    act(() => options()[1].click())
    expect(change).not.toHaveBeenCalled()
    act(() => options()[2].click())
    expect(change).toHaveBeenCalledWith('three')
    expect(options()).toHaveLength(0)
  })
  it('keeps a popup open for a queued scroll event but dismisses when its anchor moves', () => {
    act(() => app.render(<Fixture />))
    let top = 100
    const bounds = vi
      .spyOn(combo(), 'getBoundingClientRect')
      .mockImplementation(() => new DOMRect(20, top, 176, 32))
    try {
      combo().focus()
      act(() => combo().click())
      expect(options()).toHaveLength(4)
      act(() => {
        host.dispatchEvent(new Event('scroll'))
      })
      expect(options()).toHaveLength(4)
      top = 80
      act(() => {
        host.dispatchEvent(new Event('scroll'))
      })
      expect(options()).toHaveLength(0)
    } finally {
      bounds.mockRestore()
    }
  })
  it('dismisses on outside pointer and supports typeahead', () => {
    act(() => app.render(<Fixture />))
    combo().focus()
    key('最')
    expect(combo().getAttribute('aria-activedescendant')).toBe(options().at(-1)?.id)
    act(() => {
      host
        .querySelector('button')!
        .dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
    })
    expect(options()).toHaveLength(0)
  })
})
