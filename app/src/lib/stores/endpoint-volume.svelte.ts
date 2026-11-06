import {
  apiEndpointVolumeChoices,
  apiEndpointVolumeLink,
  apiEndpointVolumeSetLock,
  apiEndpointVolumeStatus,
  subscribeEngineEvents,
} from '../api/commands'
import { ENDPOINT_VOLUME_COPY_VI } from '../api/copy/endpoint-volume-copy-vi'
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
  const copy = ENDPOINT_VOLUME_COPY_VI
  switch (s.integrity) {
    case 'untouched':
      return s.lock === 'locked' ? copy.labelLocked : copy.labelUnity
    case 'altered':
      return s.muted ? copy.labelMuted : copy.labelAltered(String(s.percent ?? '?'))
    case 'unverified':
      return copy.labelUnverified
    case 'not_applicable':
    case 'not_monitored':
      return null
  }
}

export function formatRevertNotice(p: EndpointVolumeRevertedPayload): string {
  const copy = ENDPOINT_VOLUME_COPY_VI
  const before = p.previous_muted
    ? copy.revertBeforeMuted
    : p.previous_percent >= 100
      ? copy.revertBeforeBalance
      : `${p.previous_percent}%`
  return copy.revertInfo(p.name ?? copy.fallbackDeviceName, before)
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

  async refreshStatus(): Promise<void> {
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

  dismissConsent(alsoEndpointId: string | null = null): void {
    const ids = [this.status.endpoint_id, alsoEndpointId].filter(
      (id): id is string => id !== null && !this.dismissedConsent.includes(id),
    )
    if (ids.length > 0) this.dismissedConsent = [...this.dismissedConsent, ...new Set(ids)]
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
