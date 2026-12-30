import { describe, expect, it, vi, beforeEach } from 'vitest'

const api = vi.fn()
vi.mock('@/services/api', () => ({
  api: (...args: unknown[]) => api(...args),
  jsonRequest: (method: string, body: unknown) => ({ method, body }),
}))

import { applyPreflightStrategy, fetchPreflight, fetchPreflightPreferences, savePreflightPreferences } from './preflight'

describe('preflight service', () => {
  beforeEach(() => api.mockReset())

  it('sends strategy and temporary flags', async () => {
    api.mockResolvedValue({ ok: true })
    await applyPreflightStrategy('reassign', true)
    expect(api).toHaveBeenCalledWith('/api/system/preflight/apply', { method: 'POST', body: { strategy: 'reassign', temporary: true } })
  })

  it('sends confirm only for replace', async () => {
    api.mockResolvedValue({ ok: true })
    await applyPreflightStrategy('replace', false, true)
    expect(api).toHaveBeenCalledWith('/api/system/preflight/apply', { method: 'POST', body: { strategy: 'replace', temporary: false, confirm: true } })
  })

  it('reads and saves decision preferences', async () => {
    api.mockResolvedValue({})
    await fetchPreflight()
    expect(api).toHaveBeenCalledWith('/api/system/preflight')
    await fetchPreflightPreferences()
    expect(api).toHaveBeenCalledWith('/api/system/preflight/preferences')
    await savePreflightPreferences({ strategy: 'managed', clear: true })
    expect(api).toHaveBeenCalledWith('/api/system/preflight/preferences', { method: 'POST', body: { strategy: 'managed', clear: true } })
  })
})
