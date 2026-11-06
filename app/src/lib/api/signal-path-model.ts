import { SIGNAL_PATH_COPY_VI as SP, reasonCopy, type ResolvedReasonCopy } from './copy/bit-perfect-copy-vi'
import type { BackendChoice, BitPerfectDto, EffectiveBackendKind } from './types'

export type SignalNodeId = 'source' | 'decoder' | 'engine' | 'backend' | 'device'
export type SignalNodeStatus = 'ok' | 'warn'

export interface SignalPathNode {
  id: SignalNodeId
  title: string
  detail: string
  status: SignalNodeStatus
  fault: boolean
  reasons_vi: string[]
  reason_codes: string[]
  reasons: ResolvedReasonCopy[]
}

export interface SignalPathInput {
  sourceLabel: string | null
  codec?: string | null
  backend: BackendChoice | EffectiveBackendKind
  deviceLabel: string | null
  deviceName?: string | null
  bitPerfect: BitPerfectDto
  specWarnings?: string[]
  windowsVolumeLabel?: string | null
}

export function reasonCodeToNodeId(code: string): SignalNodeId | null {
  switch (code) {
    case 'LOSSY_SOURCE':
    case 'FLOAT_SOURCE':
      return 'source'
    case 'PADDING_VIOLATION':
    case 'DOP_MARKER_VIOLATION':
      return 'decoder'
    case 'UNDERRUN':
    case 'SILENCE_INSIDE_DATA':
      return 'engine'
    case 'NON_EXCLUSIVE_BACKEND':
    case 'UNVERIFIED_ASIO_WRAPPER':
      return 'backend'
    case 'FORMAT_MISMATCH':
    case 'WRITE_FAILURES':
    case 'LOSSY_TRANSPORT':
    case 'ENDPOINT_VOLUME_ALTERED':
    case 'ENDPOINT_VOLUME_UNVERIFIED':
      return 'device'
    default:
      return null
  }
}

function formatBackendNodeDetail(backend: BackendChoice | EffectiveBackendKind): string {
  switch (backend) {
    case 'wasapi_exclusive':
      return SP.backendExclusive
    case 'asio':
      return SP.backendAsio
    case 'wasapi_shared':
      return SP.backendShared
    case 'null':
    case 'file':
      return SP.backendNone
  }
}

function formatDecoderNodeDetail(
  codec: string | null | undefined,
  sourceLabel: string | null,
  codes: readonly string[],
): string {
  const cleanCodec = codec?.trim() || (sourceLabel ? sourceLabel.split(' ')[0] : '')
  const isQuantized = codes.includes('LOSSY_SOURCE') || codes.includes('FLOAT_SOURCE')
  if (cleanCodec) {
    return isQuantized ? SP.decoderQuantized(cleanCodec) : SP.decoderNative(cleanCodec)
  }
  return sourceLabel ? SP.decoderNativeGeneric : SP.decoderWaiting
}

export function buildSignalPathNodes(input: SignalPathInput): SignalPathNode[] {
  const { bitPerfect } = input
  const codes = bitPerfect.reason_codes ?? []
  const reasonsVi = bitPerfect.reasons_vi ?? []
  const isNoSession = codes.includes('NO_ACTIVE_SESSION')

  const buckets: Record<SignalNodeId, { codes: string[]; reasons: ResolvedReasonCopy[] }> = {
    source: { codes: [], reasons: [] },
    decoder: { codes: [], reasons: [] },
    engine: { codes: [], reasons: [] },
    backend: { codes: [], reasons: [] },
    device: { codes: [], reasons: [] },
  }

  codes.forEach((code, idx) => {
    const target = reasonCodeToNodeId(code)
    if (!target) return
    buckets[target].codes.push(code)
    buckets[target].reasons.push(reasonCopy(code, reasonsVi[idx]))
  })

  if (input.backend === 'wasapi_shared' && !buckets.backend.codes.includes('NON_EXCLUSIVE_BACKEND')) {
    buckets.backend.codes.push('NON_EXCLUSIVE_BACKEND')
    buckets.backend.reasons.push(reasonCopy('NON_EXCLUSIVE_BACKEND'))
  }

  if (!bitPerfect.software_volume_untouched) {
    buckets.engine.codes.push('SOFTWARE_VOLUME_MODIFIED')
    buckets.engine.reasons.push(reasonCopy('SOFTWARE_VOLUME_MODIFIED'))
  }
  if (!bitPerfect.dsp_bypassed) {
    buckets.engine.codes.push('DSP_ACTIVE')
    buckets.engine.reasons.push(reasonCopy('DSP_ACTIVE'))
  }

  const dspLabel = bitPerfect.dsp_bypassed ? SP.engineNoDsp : SP.engineDsp
  const volLabel = bitPerfect.software_volume_untouched ? SP.engineNoSoftwareVolume : SP.engineSoftwareVolume
  const baseDeviceDetail =
    input.deviceName && input.deviceLabel
      ? `${input.deviceName} • ${input.deviceLabel}`
      : (input.deviceLabel ?? input.deviceName ?? SP.noDevice)
  const deviceDetail = input.windowsVolumeLabel
    ? `${baseDeviceDetail} • ${input.windowsVolumeLabel}`
    : baseDeviceDetail

  const defs: { id: SignalNodeId; title: string; detail: string }[] = [
    {
      id: 'source',
      title: SP.nodeSource,
      detail: input.sourceLabel ?? SP.noSource,
    },
    {
      id: 'decoder',
      title: SP.nodeDecoder,
      detail: formatDecoderNodeDetail(input.codec, input.sourceLabel, codes),
    },
    {
      id: 'engine',
      title: SP.nodeEngine,
      detail: `${dspLabel} • ${volLabel}`,
    },
    {
      id: 'backend',
      title: SP.nodeBackend,
      detail: formatBackendNodeDetail(input.backend),
    },
    {
      id: 'device',
      title: SP.nodeDevice,
      detail: deviceDetail,
    },
  ]

  const idleReason = reasonCopy('NO_ACTIVE_SESSION')
  return defs.map((def) => {
    const b = buckets[def.id]
    const hasFault = b.codes.length > 0
    if (isNoSession && !hasFault) {
      return {
        ...def,
        status: 'warn',
        fault: false,
        reasons_vi: [idleReason.short],
        reason_codes: ['NO_ACTIVE_SESSION'],
        reasons: [idleReason],
      }
    }
    return {
      ...def,
      status: hasFault ? 'warn' : 'ok',
      fault: hasFault,
      reasons_vi: b.reasons.map((r) => r.short),
      reason_codes: b.codes,
      reasons: b.reasons,
    }
  })
}
