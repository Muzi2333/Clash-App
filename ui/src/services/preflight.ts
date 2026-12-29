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

export function applyPreflightStrategy(strategy: string, temporary = false): Promise<Record<string, unknown>> {
  return api<Record<string, unknown>>('/api/system/preflight/apply', jsonRequest('POST', { strategy, temporary }))
}
