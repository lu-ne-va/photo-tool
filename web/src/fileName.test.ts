import { expect, test } from "vitest"
import { fileParts, nameDate, nameProblem } from "./fileName"

test("fileParts keeps the folder and the extension", () => {
  expect(fileParts("2019/january/photo.jpg")).toEqual({
    folder: "2019/january/",
    stem: "photo",
    extension: "jpg",
  })
  expect(fileParts("notes")).toEqual({ folder: "", stem: "notes", extension: null })
})

test("nameDate prefers content created, then the earliest file date", () => {
  expect(nameDate({ contentCreated: "2023-11-06T21:19:13+00:00" })).toBe(ymd("2023-11-06T21:19:13+00:00"))
  expect(
    nameDate({
      contentCreated: null,
      fileCreated: "2020-05-02T00:00:00Z",
      fileModified: "2024-01-01T00:00:00Z",
    }),
  ).toBe(ymd("2020-05-02T00:00:00Z"))
  expect(nameDate({ contentCreated: null, fileCreated: null, fileModified: null })).toBeNull()
})

function ymd(value: string) {
  const date = new Date(value)
  const month = String(date.getMonth() + 1).padStart(2, "0")
  const day = String(date.getDate()).padStart(2, "0")
  return `${date.getFullYear()}-${month}-${day}`
}

test("nameProblem trims and refuses names the file system would reject", () => {
  expect(nameProblem("  photo  ", "jpg")).toBeNull()
  expect(nameProblem("   ", "jpg")).toBe("Enter a file name")
  expect(nameProblem("a/b", "jpg")).toBe("That name contains a character the file system rejects")
  expect(nameProblem("a:b", "jpg")).toBe("That name contains a character the file system rejects")
  expect(nameProblem(".", null)).toBe("That name cannot be used")
})
