import { describe, expect, it } from 'vitest'
import { ERROR_DETAIL_SEPARATOR, NOTICE_JOINER, splitErrorDetail } from '../api/error-detail-split'

describe('splitErrorDetail', () => {
  it('keeps every main sentence of notices joined with a bullet', () => {
    const joined = [
      `Không tìm thấy a.flac.${ERROR_DETAIL_SEPARATOR}C:\\Nhạc\\a.flac`,
      `App chưa đọc được định dạng của b.txt.${ERROR_DETAIL_SEPARATOR}C:\\Nhạc\\b.txt`,
    ].join(NOTICE_JOINER)
    expect(splitErrorDetail(joined)).toEqual({
      messages: ['Không tìm thấy a.flac.', 'App chưa đọc được định dạng của b.txt.'],
      details: ['C:\\Nhạc\\a.flac', 'C:\\Nhạc\\b.txt'],
    })
  })

  it('leaves a message without separator untouched', () => {
    expect(splitErrorDetail('Tên playlist không được để trống.')).toEqual({
      messages: ['Tên playlist không được để trống.'],
      details: [],
    })
  })

  it('does not cut a frontend String(err) that has no separator', () => {
    const err = String(new Error('network: timeout after 5s. retrying'))
    expect(splitErrorDetail(err).messages).toEqual([err])
  })

  it('splits only at the first separator of each notice', () => {
    const text = `Câu chính.${ERROR_DETAIL_SEPARATOR}chi tiết 1${ERROR_DETAIL_SEPARATOR}chi tiết 2`
    expect(splitErrorDetail(text).details).toEqual([`chi tiết 1${ERROR_DETAIL_SEPARATOR}chi tiết 2`])
  })

  it('returns nothing for empty input', () => {
    expect(splitErrorDetail(null)).toEqual({ messages: [], details: [] })
    expect(splitErrorDetail('')).toEqual({ messages: [], details: [] })
  })
})
