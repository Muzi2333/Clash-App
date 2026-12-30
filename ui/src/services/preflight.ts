import { api, jsonRequest } from '@/services/api'

export interface PreflightOccupant {
  pid?: number
  exe?: string
  name?: string
  kind: string
  terminatable: boolean
  reason?: string
}

export interface PreflightListener {
  key: string
  label: string
  network: string
  address: string
  port: number
  status: string
  occupant?: PreflightOccupant
}

export interface PreflightReport {
  generatedAt: number
  effectiveMode: string
  managedRunning: boolean
  conflicts: PreflightListener[]
  listeners: PreflightListener[]
  externalController?: { pid: number; controller?: string; version?: string; kind: string } | null
  options: string[]
  recommended: string
  summary: string
  environment: Record<string, unknown>
}

export function fetchPreflight(): Promise<PreflightReport> {
  return api<PreflightReport>('/api/system/preflight')
}

export function applyPreflightStrategy(strategy: string, temporary = false, confirm = false): Promise<Record<string, unknown>> {
  const body: Record<string, unknown> = { strategy, temporary }
  if (confirm) body.confirm = true
  return api<Record<string, unknown>>('/api/system/preflight/apply', jsonRequest('POST', body))
}

export interface PreflightPreferences {
  rememberedStrategy?: string
  portMap?: Record<string, number>
  lastEnvironmentHash?: string
  updatedAt?: number
  tempPorts?: Record<string, number>
}

export function fetchPreflightPreferences(): Promise<PreflightPreferences> {
  return api<PreflightPreferences>('/api/system/preflight/preferences')
}

export function savePreflightPreferences(payload: { strategy?: string; ports?: Record<string, unknown> | undefined; clear?: boolean }): Promise<PreflightPreferences> {
  return api<PreflightPreferences>('/api/system/preflight/preferences', jsonRequest('POST', payload))
}
