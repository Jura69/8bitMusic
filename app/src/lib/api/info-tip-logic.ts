export type InfoTipPlacement = 'up' | 'down'
export type InfoTipEvent = 'pointerenter' | 'pointerleave' | 'focus' | 'blur' | 'click' | 'escape' | 'outside'

export interface InfoTipState {
  hovered: boolean
  focused: boolean
  pinned: boolean
}

export const INFO_TIP_CLOSED: InfoTipState = Object.freeze({ hovered: false, focused: false, pinned: false })

export function reduceInfoTip(state: InfoTipState, event: InfoTipEvent): InfoTipState {
  switch (event) {
    case 'pointerenter':
      return { ...state, hovered: true }
    case 'pointerleave':
      return { ...state, hovered: false }
    case 'focus':
      return { ...state, focused: true }
    case 'blur':
      return { ...state, focused: false }
    case 'click':
      return state.pinned ? INFO_TIP_CLOSED : { ...state, pinned: true }
    case 'escape':
    case 'outside':
      return INFO_TIP_CLOSED
  }
}

export function isInfoTipOpen(state: InfoTipState): boolean {
  return state.pinned || state.hovered || state.focused
}

export interface VerticalSpace {
  triggerTop: number
  triggerBottom: number
  tipHeight: number
  viewportHeight: number
  margin?: number
}

export function chooseInfoTipPlacement(preferred: InfoTipPlacement, space: VerticalSpace): InfoTipPlacement {
  const margin = space.margin ?? 8
  const roomUp = space.triggerTop - margin
  const roomDown = space.viewportHeight - space.triggerBottom - margin
  const fitsUp = roomUp >= space.tipHeight
  const fitsDown = roomDown >= space.tipHeight
  if (preferred === 'up' ? fitsUp : fitsDown) return preferred
  if (preferred === 'up' ? fitsDown : fitsUp) return preferred === 'up' ? 'down' : 'up'
  return roomUp >= roomDown ? 'up' : 'down'
}

export interface HorizontalSpace {
  triggerCenterX: number
  tipWidth: number
  viewportWidth: number
  margin?: number
}

export function clampInfoTipShift(space: HorizontalSpace): number {
  const margin = space.margin ?? 8
  const half = space.tipWidth / 2
  const left = space.triggerCenterX - half
  const right = space.triggerCenterX + half
  if (left < margin) return margin - left
  if (right > space.viewportWidth - margin) return space.viewportWidth - margin - right
  return 0
}
