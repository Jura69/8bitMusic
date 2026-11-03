export type CoverSize = 'xs' | 's' | 'l'

const COVER_ID_PATTERN = /^[0-9a-f]{32}$/
const HEX_COLOR_PATTERN = /^#[0-9a-fA-F]{6}$/
const VALID_SIZES: ReadonlySet<string> = new Set<CoverSize>(['xs', 's', 'l'])

/**
 * Builds the WebView2 custom-scheme URL (`http://cover.localhost/<id>/<size>`)
 * for a validated 32-character lowercase hex cover ID and size tier.
 * Returns `null` for any malformed/untrusted ID or size.
 */
export function coverUrl(
  id: string | null | undefined,
  size: CoverSize = 's',
): string | null {
  if (typeof id !== 'string' || !COVER_ID_PATTERN.test(id)) {
    return null
  }
  if (typeof size !== 'string' || !VALID_SIZES.has(size)) {
    return null
  }
  return `http://cover.localhost/${id}/${size}`
}

/**
 * Validates a `#RRGGBB` dominant background color string from the catalog.
 */
export function sanitizeDominantColor(color: string | null | undefined): string | null {
  if (typeof color !== 'string' || !HEX_COLOR_PATTERN.test(color)) {
    return null
  }
  return color
}
