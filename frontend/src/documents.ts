import { unzipSync } from 'fflate'

export type Format = 'pdf' | 'doc' | 'docx' | 'bin'

const ole = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]

// The TIS response MIME type and filename are not reliable. Read ZIP
// metadata without inflating attachments or accepting unrelated Office files.
export function documentFormat(bytes: Uint8Array): Format {
  if (ole.every((n, i) => bytes[i] === n)) return 'doc'
  if (bytes[0] === 0x50 && bytes[1] === 0x4b) {
    let word = false, types = false, expanded = 0, count = 0
    try {
      unzipSync(bytes, { filter: entry => {
        expanded += entry.originalSize
        if (++count > 4096 || expanded > 96 * 1024 * 1024) throw new RangeError()
        word ||= entry.name === 'word/document.xml'
        types ||= entry.name === '[Content_Types].xml'
        return false
      } })
      if (word && types) return 'docx'
    } catch {
      return 'bin'
    }
  } else if (new TextDecoder().decode(bytes.subarray(0,1024)).includes('%PDF-')) return 'pdf'
  return 'bin'
}
