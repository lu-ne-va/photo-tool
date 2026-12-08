import { expect, test } from "vitest"
import { formatContentCreated, formatSize } from "./format"

test("formatSize uses the row's units", () => {
  expect(formatSize(4200000)).toBe("4.2 MB")
  expect(formatSize(4000000)).toBe("4 MB")
  expect(formatSize(380000)).toBe("380 KB")
  expect(formatSize(12)).toBe("12 B")
})

test("formatContentCreated uses the row's date style", () => {
  const value = "2023-11-06T21:19:13+00:00"
  expect(formatContentCreated(value)).toBe(
    new Intl.DateTimeFormat("en-US", {
      month: "short",
      day: "numeric",
      year: "numeric",
      hour: "numeric",
      minute: "2-digit",
    }).format(new Date(value)),
  )
  expect(formatContentCreated("not-a-date")).toBe("not-a-date")
})