export const ERROR_DETAIL_SEPARATOR = '\u001F'
export const NOTICE_JOINER = ' • '

export interface SplitErrorDetail {
  messages: string[]
  details: string[]
}

export function splitErrorDetail(text: string | null | undefined): SplitErrorDetail {
  const messages: string[] = []
  const details: string[] = []
  for (const notice of (text ?? '').split(NOTICE_JOINER)) {
    const cut = notice.indexOf(ERROR_DETAIL_SEPARATOR)
    const main = (cut >= 0 ? notice.slice(0, cut) : notice).trim()
    const detail = cut >= 0 ? notice.slice(cut + 1).trim() : ''
    if (main) messages.push(main)
    if (detail) details.push(detail)
  }
  return { messages, details }
}
