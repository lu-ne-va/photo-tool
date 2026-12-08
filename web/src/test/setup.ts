import { cleanup } from "@testing-library/react"
import "@testing-library/jest-dom/vitest"
import { afterEach } from "vitest"

class ResizeObserverPolyfill {
  observe() {}
  unobserve() {}
  disconnect() {}
}

window.ResizeObserver = ResizeObserverPolyfill as typeof ResizeObserver

if (typeof Element.prototype.getAnimations !== "function") {
  Element.prototype.getAnimations = () => []
}

if (typeof window.matchMedia !== "function") {
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent() {
      return false
    },
    onchange: null,
  })) as typeof window.matchMedia
}

afterEach(() => {
  cleanup()
})
