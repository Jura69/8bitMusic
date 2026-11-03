import { describe, expect, it } from 'vitest'
import { coverUrl, sanitizeDominantColor, type CoverSize } from '../api/cover-url'

describe('coverUrl builder and validation (Scenario #4)', () => {
  const validId = '0123456789abcdef0123456789abcdef'

  it('builds http://cover.localhost/<id>/<size> for valid 32-char lowercase hex IDs', () => {
    expect(coverUrl(validId, 'xs')).toBe(`http://cover.localhost/${validId}/xs`)
    expect(coverUrl(validId, 's')).toBe(`http://cover.localhost/${validId}/s`)
    expect(coverUrl(validId, 'l')).toBe(`http://cover.localhost/${validId}/l`)
    expect(coverUrl(validId)).toBe(`http://cover.localhost/${validId}/s`)
  })

  it('returns null for null, undefined, empty, uppercase, traversal, or wrong-length IDs', () => {
    expect(coverUrl(null, 's')).toBeNull()
    expect(coverUrl(undefined, 's')).toBeNull()
    expect(coverUrl('', 's')).toBeNull()
    expect(coverUrl(validId.toUpperCase(), 's')).toBeNull()
    expect(coverUrl(validId.slice(0, 31), 's')).toBeNull()
    expect(coverUrl(`${validId}0`, 's')).toBeNull()
    expect(coverUrl('../library.sqlite3', 's')).toBeNull()
    expect(coverUrl('%2e%2e/0123456789abcdef0123456789', 's')).toBeNull()
    expect(coverUrl('0123456789abcdef0123456789abcdeg', 's')).toBeNull()
  })

  it('returns null for unknown size tiers', () => {
    expect(coverUrl(validId, 'xl' as unknown as CoverSize)).toBeNull()
    expect(coverUrl(validId, '' as unknown as CoverSize)).toBeNull()
    expect(coverUrl(validId, '../s' as unknown as CoverSize)).toBeNull()
  })

  it('sanitizes dominant hex colors safely', () => {
    expect(sanitizeDominantColor('#181D27')).toBe('#181D27')
    expect(sanitizeDominantColor('#abcdef')).toBe('#abcdef')
    expect(sanitizeDominantColor(null)).toBeNull()
    expect(sanitizeDominantColor('red; background: url(evil)')).toBeNull()
  })
})
