import { useRef, useState, type KeyboardEvent, type Ref } from "react"

export function useListKeyboard(count: number, disabled?: (index: number) => boolean) {
  const [activeIndex, setActiveIndex] = useState(0)
  const items = useRef<Array<HTMLElement | null>>([])

  function setItem<T extends HTMLElement>(index: number): Ref<T> {
    return (node) => {
      items.current[index] = node
    }
  }

  function enabled(index: number) {
    return index >= 0 && index < count && !disabled?.(index)
  }

  function onKeyDown(event: KeyboardEvent<HTMLElement>) {
    const target = event.target
    if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) return
    if (count === 0) return
    const current = items.current.findIndex((item) => item === target || item?.contains(target as Node))
    const start = current >= 0 ? current : Math.min(activeIndex, count - 1)
    let next = start
    if (event.key === "ArrowDown") {
      for (let index = start + 1; index < count; index += 1) {
        if (enabled(index)) {
          next = index
          break
        }
      }
    } else if (event.key === "ArrowUp") {
      for (let index = start - 1; index >= 0; index -= 1) {
        if (enabled(index)) {
          next = index
          break
        }
      }
    } else if (event.key === "Home") {
      for (let index = 0; index < count; index += 1) {
        if (enabled(index)) {
          next = index
          break
        }
      }
    } else if (event.key === "End") {
      for (let index = count - 1; index >= 0; index -= 1) {
        if (enabled(index)) {
          next = index
          break
        }
      }
    } else {
      return
    }
    event.preventDefault()
    if (next === start) return
    setActiveIndex(next)
    items.current[next]?.focus()
  }

  const current = count === 0 ? 0 : Math.min(activeIndex, count - 1)
  return { current, setItem, onKeyDown }
}
