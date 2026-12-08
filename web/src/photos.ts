const photoExtension =
  /\.(jpe?g|png|gif|webp|bmp|tiff?|heic|heif|dng|cr2|cr3|nef|nrw|arw|srf|sr2|raf|orf|rw2|raw|pef|srw|x3f|erf|mrw|dcr|kdc|3fr|fff|iiq|rwl|mos|mef|cap)$/i

const browserExtension = /\.(jpe?g|png|gif|webp|bmp)$/i

const videoExtension = /\.(mov|mp4|m4v|avi|mkv|webm|mpg|mpeg|3gp|mts|m2ts)$/i

export function isPhotoPath(path: string) {
  return photoExtension.test(path)
}

export function isVideoPath(path: string) {
  return videoExtension.test(path)
}

export function showsGeneratedPreview(path: string) {
  return isPhotoPath(path) && !browserExtension.test(path)
}