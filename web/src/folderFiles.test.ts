import { expect, test } from "vitest"
import { folderRows, type FolderFile } from "./folderFiles"

const files: FolderFile[] = [
  { name: "b.jpg", relativePath: "trip/b.jpg", contentCreated: "2020-02-02T00:00:00Z", memberId: 2, groupId: 9, groupCopyCount: 4 },
  { name: "a.jpg", relativePath: "trip/a.jpg", contentCreated: "2020-01-01T00:00:00Z", memberId: 1, groupId: 9, groupCopyCount: 4 },
  { name: "c.jpg", relativePath: "trip/c.jpg", contentCreated: null, memberId: null, groupId: null, groupCopyCount: null },
  { name: "d.jpg", relativePath: "trip/d.jpg", contentCreated: "2024-05-05T00:00:00Z", memberId: null, groupId: null, groupCopyCount: null },
]

test("one group row uses the earliest date and the first name", () => {
  const rows = folderRows(files, "name-asc")
  expect(rows.map((row) => row.name)).toEqual(["a.jpg", "c.jpg", "d.jpg"])
  const group = rows[0]
  expect(group.kind).toBe("group")
  if (group.kind !== "group") return
  expect(group.filesFromFolder).toBe(2)
  expect(group.copyCount).toBe(4)
  expect(group.contentCreated).toBe("2020-01-01T00:00:00Z")
  expect(group.memberIds).toEqual([1, 2])
})

test("date and copy sorts put undated rows last and count a loose file as one", () => {
  expect(folderRows(files, "date-newest").map((row) => row.name)).toEqual(["d.jpg", "a.jpg", "c.jpg"])
  expect(folderRows(files, "date-oldest").map((row) => row.name)).toEqual(["a.jpg", "d.jpg", "c.jpg"])
  expect(folderRows(files, "copies-asc").map((row) => row.name)).toEqual(["c.jpg", "d.jpg", "a.jpg"])
  expect(folderRows(files, "copies-desc").map((row) => row.name)).toEqual(["a.jpg", "c.jpg", "d.jpg"])
  expect(folderRows(files, "name-desc").map((row) => row.name)).toEqual(["d.jpg", "c.jpg", "a.jpg"])
})