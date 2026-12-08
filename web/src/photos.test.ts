import { expect, test } from "vitest"
import { showsGeneratedPreview } from "./photos"

test("browser-shown photos are not generated previews", () => {
  for (const path of ["a.jpg", "a.JPEG", "a.jpeg", "a.png", "a.gif", "a.webp", "a.bmp"]) {
    expect(showsGeneratedPreview(path)).toBe(false)
  }
})

test("other photos are generated previews", () => {
  for (const path of ["a.heic", "a.HEIC", "a.tif", "a.tiff", "a.cr2", "a.nef", "folder/img.arw"]) {
    expect(showsGeneratedPreview(path)).toBe(true)
  }
})

test("files that are not photos are not generated previews", () => {
  expect(showsGeneratedPreview("clip.mp4")).toBe(false)
  expect(showsGeneratedPreview("notes.txt")).toBe(false)
})