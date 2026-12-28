// SPDX-License-Identifier: GPL-3.0-only
import { Check, ChevronDown } from 'lucide-react'
import {
  Children,
  isValidElement,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'

type OptionElement = {
  value?: string | number
  label?: string
  title?: string
  disabled?: boolean
  children?: ReactNode
}
type Option = { value: string; label: string; disabled: boolean; group?: string; title?: string }
function plainText(node: ReactNode): string {
  return Children.toArray(node)
    .map((child) =>
      typeof child === 'string' || typeof child === 'number'
        ? String(child)
        : isValidElement<OptionElement>(child)
          ? plainText(child.props.children)
          : '',
    )
    .join('')
    .trim()
}
function collectOptions(children: ReactNode, group?: string, disabled = false): Option[] {
  const options: Option[] = []
  Children.forEach(children, (child) => {
    if (!isValidElement<OptionElement>(child)) return
    if (child.type === 'optgroup') {
      options.push(
        ...collectOptions(
          child.props.children,
          child.props.label,
          disabled || !!child.props.disabled,
        ),
      )
    } else if (child.type === 'option') {
      const label = child.props.label || plainText(child.props.children)
      options.push({
        value: String(child.props.value ?? label),
        label,
        disabled: disabled || !!child.props.disabled,
        group,
        title: child.props.title,
      })
    }
  })
  return options
}

interface Props {
  value: string | number
  onValueChange: (value: string) => void
  children: ReactNode
  disabled?: boolean
  id?: string
  className?: string
  'aria-label'?: string
  'aria-labelledby'?: string
}

/** One select-only combobox across settings and sidebar. The trigger retains
 * DOM focus; aria-activedescendant follows the keyboard/pointer highlight.
 * Options never enter the containing modal's tab cycle. */
export default function Select({
  value,
  onValueChange,
  children,
  disabled = false,
  id,
  className,
  ...aria
}: Props) {
  const uid = useId()
  const popupId = uid + '-list'
  const trigger = useRef<HTMLButtonElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const anchorRect = useRef<DOMRect | null>(null)
  const typeahead = useRef({ text: '', at: 0 })
  const options = collectOptions(children)
  const selected = options.findIndex((o) => o.value === String(value))
  const [open, setOpen] = useState(false)
  const [active, setActive] = useState(-1)
  const [placement, setPlacement] = useState<CSSProperties>({ visibility: 'hidden' })
  const [keyboard, setKeyboard] = useState(false)
  const enabled = options.map((o, i) => (o.disabled ? -1 : i)).filter((i) => i >= 0)
  const close = () => {
    setOpen(false)
    typeahead.current = { text: '', at: 0 }
  }
  const show = (direction: 'first' | 'last' | 'selected' = 'selected', viaKeyboard = false) => {
    if (disabled || !enabled.length) return
    trigger.current?.focus()
    setKeyboard(viaKeyboard)
    setActive(
      direction === 'first'
        ? enabled[0]
        : direction === 'last'
          ? enabled.at(-1)!
          : enabled.includes(selected)
            ? selected
            : enabled[0],
    )
    setOpen(true)
  }
  const pick = (index: number) => {
    const option = options[index]
    if (!option || option.disabled || disabled) return
    if (option.value !== String(value)) onValueChange(option.value)
    close()
    trigger.current?.focus()
  }
  function keydown(e: KeyboardEvent<HTMLButtonElement>) {
    if (disabled) return
    const key = e.key
    if (key === 'Tab') {
      close()
      return
    }
    if (
      !['ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter', ' ', 'Escape'].includes(key) &&
      (key.length !== 1 || e.ctrlKey || e.metaKey || e.altKey)
    )
      return
    if (key === 'Escape' && !open) return
    e.preventDefault()
    e.stopPropagation()
    if (key === 'Escape') {
      close()
      return
    }
    if (!open && ['ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter', ' '].includes(key)) {
      show(key === 'Home' ? 'first' : key === 'End' ? 'last' : 'selected', true)
      return
    }
    setKeyboard(true)
    if (key === 'Enter' || key === ' ') {
      pick(active)
      return
    }
    if (key === 'Home') {
      setActive(enabled[0] ?? -1)
      return
    }
    if (key === 'End') {
      setActive(enabled.at(-1) ?? -1)
      return
    }
    if (key === 'ArrowDown' || key === 'ArrowUp') {
      const index = enabled.indexOf(active)
      const next = Math.max(0, Math.min(enabled.length - 1, index + (key === 'ArrowDown' ? 1 : -1)))
      setActive(enabled[next] ?? -1)
      return
    }
    const now = Date.now()
    const search =
      (now - typeahead.current.at < 700 ? typeahead.current.text : '') + key.toLocaleLowerCase()
    typeahead.current = { text: search, at: now }
    const found = enabled.find((index) =>
      options[index].label.toLocaleLowerCase().startsWith(search),
    )
    if (found !== undefined) {
      if (!open) setOpen(true)
      setActive(found)
    }
  }
  useLayoutEffect(() => {
    if (!open) return
    const el = trigger.current
    const popup = list.current
    if (!el || !popup) return
    const rect = el.getBoundingClientRect()
    anchorRect.current = rect
    const gap = 4,
      margin = 8
    const width = Math.min(
      Math.max(rect.width, popup.scrollWidth + (popup.offsetWidth - popup.clientWidth), 176),
      window.innerWidth - 2 * margin,
      400,
    )
    const below = window.innerHeight - rect.bottom - margin - gap
    const above = rect.top - margin - gap
    const desired = Math.min(popup.scrollHeight + (popup.offsetHeight - popup.clientHeight), 320)
    const down = below >= desired || below >= above
    const maxHeight = Math.max(0, Math.min(desired, down ? below : above))
    const top = down ? rect.bottom + gap : rect.top - gap - maxHeight
    setPlacement({
      width,
      left: Math.max(margin, Math.min(rect.right - width, window.innerWidth - margin - width)),
      top: Math.max(margin, top),
      maxHeight,
      visibility: 'visible',
    })
  }, [open, children])
  useEffect(() => {
    if (!open) return
    const outside = (e: PointerEvent) => {
      const target = e.target
      if (
        target instanceof Node &&
        !trigger.current?.contains(target) &&
        !list.current?.contains(target)
      )
        close()
    }
    const scroll = (e: Event) => {
      if (list.current?.contains(e.target as Node)) return
      // Chromium can dispatch the trigger's earlier scroll-into-view event
      // after the popup has already been positioned. Only dismiss if the
      // anchor actually moved since layout, not for a queued stale event.
      const before = anchorRect.current
      const now = trigger.current?.getBoundingClientRect()
      if (
        !before ||
        !now ||
        before.x !== now.x ||
        before.y !== now.y ||
        before.width !== now.width ||
        before.height !== now.height
      )
        close()
    }
    const resize = () => close()
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('scroll', scroll, true)
    window.addEventListener('resize', resize)
    return () => {
      document.removeEventListener('pointerdown', outside, true)
      document.removeEventListener('scroll', scroll, true)
      window.removeEventListener('resize', resize)
    }
  }, [open])
  useEffect(() => {
    if (disabled) setOpen(false)
  }, [disabled])
  useEffect(() => {
    if (open && keyboard && active >= 0)
      document.getElementById(popupId + '-' + active)?.scrollIntoView({ block: 'nearest' })
  }, [open, active, keyboard, popupId])
  return (
    <>
      <button
        type="button"
        ref={trigger}
        id={id ?? uid + '-trigger'}
        className={['app-select', className].filter(Boolean).join(' ')}
        role="combobox"
        aria-haspopup="listbox"
        aria-expanded={open && !disabled}
        aria-controls={open ? popupId : undefined}
        aria-activedescendant={open && active >= 0 ? popupId + '-' + active : undefined}
        aria-owns={open ? popupId : undefined}
        disabled={disabled}
        {...aria}
        data-value={String(value)}
        data-select-open={open && !disabled ? '' : undefined}
        onClick={(e) => {
          e.preventDefault()
          e.stopPropagation()
          if (open) close()
          else show()
        }}
        onKeyDown={keydown}
        onBlur={() => {
          if (open) close()
        }}
      >
        <span
          className="app-select-value"
          title={
            options[selected]?.title ??
            ((options[selected]?.label.length ?? 0) > 30 ? options[selected]?.label : undefined)
          }
        >
          {options[selected]?.label ?? String(value)}
        </span>
        <ChevronDown size={15} aria-hidden="true" className="app-select-arrow" />
      </button>
      {open &&
        !disabled &&
        createPortal(
          <div
            ref={list}
            id={popupId}
            className="ctx-menu app-select-menu"
            role="listbox"
            aria-label={aria['aria-label']}
            aria-labelledby={
              aria['aria-label'] ? undefined : aria['aria-labelledby'] || id || uid + '-trigger'
            }
            style={placement}
            onMouseDown={(e) => e.preventDefault()}
            onClick={(e) => e.stopPropagation()}
          >
            {options.map((option, index) => (
              <div key={option.value}>
                {option.group && option.group !== options[index - 1]?.group && (
                  <div className="app-select-group" role="presentation">
                    {option.group}
                  </div>
                )}
                <div
                  role="option"
                  id={popupId + '-' + index}
                  aria-selected={selected === index}
                  aria-disabled={option.disabled || undefined}
                  className={
                    'ctx-item app-select-option' +
                    (selected === index ? ' is-selected' : '') +
                    (active === index ? ' is-highlighted' : '') +
                    (active === index && keyboard ? ' is-keyboard' : '') +
                    (option.disabled ? ' is-disabled' : '')
                  }
                  onPointerEnter={() => {
                    if (!option.disabled) {
                      setKeyboard(false)
                      setActive(index)
                    }
                  }}
                  onClick={() => pick(index)}
                >
                  <span
                    title={option.title ?? (option.label.length > 30 ? option.label : undefined)}
                  >
                    {option.label}
                  </span>
                  <Check size={14} className="app-select-check" aria-hidden="true" />
                </div>
              </div>
            ))}
          </div>,
          document.body,
        )}
    </>
  )
}
