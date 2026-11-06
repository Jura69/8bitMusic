import {
  apiEndpointVolumeChoices,
  apiEndpointVolumeLink,
  apiEndpointVolumeSetLock,
  apiEndpointVolumeStatus,
  subscribeEngineEvents,
} from '../api/commands'
import type {
  EndpointChoiceDto,
  EndpointVolumeRevertedPayload,
  EndpointVolumeStatusDto,
} from '../api/types'

const IDLE_STATUS: EndpointVolumeStatusDto = {
  endpoint_id: null,
  name: null,
  percent: null,
  muted: false,
  integrity: 'not_monitored',
  lock: 'unset',
  consent_required: false,
}

export function formatWindowsVolumeLabel(s: EndpointVolumeStatusDto): string | null {
  switch (s.integrity) {
    case 'untouched':
      return s.lock === 'locked' ? 'Volume Windows: khóa 100%' : 'Volume Windows: 100%'
    case 'altered':
      return s.muted
        ? 'Volume Windows: tắt tiếng — đang can thiệp'
        : `Volume Windows: ${s.percent ?? '?'}% — đang can thiệp`
    case 'unverified':
      return 'Volume Windows: chưa xác minh'
    case 'not_applicable':
    case 'not_monitored':
      return null
  }
}

export function formatRevertNotice(p: EndpointVolumeRevertedPayload): string {
  const name = p.name ?? 'thiết bị'
  const before = p.previous_muted
    ? 'tắt tiếng'
    : p.previous_percent >= 100
      ? 'cân bằng kênh L/R'
      : `${p.previous_percent}%`
  return `Windows vừa đổi volume ${name} (${before}) — đã khóa lại 100%. Hãy chỉnh âm lượng trên DAC (chế độ volume của DAC).`
}

class EndpointVolumeStore {
  status = $state<EndpointVolumeStatusDto>({ ...IDLE_STATUS })
  choices = $state<EndpointChoiceDto[]>([])
  revertNotice = $state<string | null>(null)
  dismissedConsent = $state<string[]>([])
  manualConsent = $state(false)
  busy = $state(false)
  error = $state<string | null>(null)

  windowsVolumeLabel = $derived(formatWindowsVolumeLabel(this.status))
  isLocked = $derived(this.status.lock === 'locked')
  consentOpen = $derived(
    this.status.endpoint_id !== null &&
      this.status.lock !== 'locked' &&
      (this.manualConsent ||
        (this.status.consent_required &&
          !this.dismissedConsent.includes(this.status.endpoint_id))),
  )

  async init(): Promise<void> {
    await subscribeEngineEvents({
      onEndpointVolumeChanged: (s) => {
        this.status = s
      },
      onEndpointVolumeReverted: (p) => {
        this.revertNotice = formatRevertNotice(p)
      },
    })
    const s = await apiEndpointVolumeStatus()
    if (s) this.status = s
  }

  async setLock(lock: boolean): Promise<void> {
    const id = this.status.endpoint_id
    if (!id || this.busy) return
    this.busy = true
    this.error = null
    try {
      const s = await apiEndpointVolumeSetLock(id, lock)
      if (s) this.status = s
      this.manualConsent = false
    } catch (e) {
      this.error = String(e)
    } finally {
      this.busy = false
    }
  }

  requestLock(): void {
    this.manualConsent = true
  }

  dismissConsent(): void {
    const id = this.status.endpoint_id
    if (id && !this.dismissedConsent.includes(id)) {
      this.dismissedConsent = [...this.dismissedConsent, id]
    }
    this.manualConsent = false
  }

  clearRevertNotice(): void {
    this.revertNotice = null
  }

  async loadChoices(): Promise<void> {
    this.choices = await apiEndpointVolumeChoices()
  }

  async link(asioName: string, endpointId: string | null): Promise<void> {
    await apiEndpointVolumeLink(asioName, endpointId)
  }
}

export const endpointVolumeStore = new EndpointVolumeStore()
