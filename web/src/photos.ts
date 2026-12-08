const photoExtension = /\.(jpe?g|png|gif|webp|bmp|tiff?|heic|heif|dng)$/i

export function isPhotoPath(path: string) {
  return photoExtension.test(path)
}
