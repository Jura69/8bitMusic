import { describe, expect, it } from 'vitest'
import {
  INFO_TIP_CLOSED,
  chooseInfoTipPlacement,
  clampInfoTipShift,
  isInfoTipOpen,
  reduceInfoTip,
  type InfoTipEvent,
  type InfoTipState,
} from '../api/info-tip-logic'

function run(events: InfoTipEvent[], start: InfoTipState = INFO_TIP_CLOSED): InfoTipState {
  return events.reduce(reduceInfoTip, start)
}

describe('InfoTip open/pin/close', () => {
  it('opens on hover and closes when the pointer leaves', () => {
    expect(isInfoTipOpen(run(['pointerenter']))).toBe(true)
    expect(isInfoTipOpen(run(['pointerenter', 'pointerleave']))).toBe(false)
  })

  it('opens on keyboard focus and closes on blur while unpinned', () => {
    expect(isInfoTipOpen(run(['focus']))).toBe(true)
    expect(isInfoTipOpen(run(['focus', 'blur']))).toBe(false)
  })

  it('stays open after click even when hover and focus end', () => {
    const pinned = run(['pointerenter', 'focus', 'click', 'pointerleave', 'blur'])
    expect(pinned.pinned).toBe(true)
    expect(isInfoTipOpen(pinned)).toBe(true)
  })

  it('a second click unpins and closes immediately', () => {
    const state = run(['pointerenter', 'focus', 'click', 'click'])
    expect(state).toEqual(INFO_TIP_CLOSED)
    expect(isInfoTipOpen(state)).toBe(false)
  })

  it('Escape and outside click close a pinned tip', () => {
    expect(isInfoTipOpen(run(['click', 'escape']))).toBe(false)
    expect(isInfoTipOpen(run(['focus', 'click', 'outside']))).toBe(false)
  })
})

describe('InfoTip placement', () => {
  const base = { triggerTop: 300, triggerBottom: 320, tipHeight: 100, viewportHeight: 800 }

  it('keeps the preferred side when it fits', () => {
    expect(chooseInfoTipPlacement('up', base)).toBe('up')
    expect(chooseInfoTipPlacement('down', base)).toBe('down')
  })

  it('flips down when there is no room above', () => {
    expect(chooseInfoTipPlacement('up', { ...base, triggerTop: 40, triggerBottom: 60 })).toBe('down')
  })

  it('flips up when there is no room below', () => {
    expect(chooseInfoTipPlacement('down', { ...base, triggerTop: 740, triggerBottom: 760 })).toBe('up')
  })

  it('picks the larger side when neither fits', () => {
    const tight = { triggerTop: 60, triggerBottom: 80, tipHeight: 500, viewportHeight: 400 }
    expect(chooseInfoTipPlacement('up', tight)).toBe('down')
  })

  it('shifts horizontally to stay inside the window', () => {
    expect(clampInfoTipShift({ triggerCenterX: 400, tipWidth: 280, viewportWidth: 1000 })).toBe(0)
    expect(clampInfoTipShift({ triggerCenterX: 20, tipWidth: 280, viewportWidth: 1000 })).toBe(128)
    expect(clampInfoTipShift({ triggerCenterX: 990, tipWidth: 280, viewportWidth: 1000 })).toBe(-138)
  })
})
