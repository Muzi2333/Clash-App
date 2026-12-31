import { describe, expect, it } from 'vitest'
import { compareVersions } from './useReleaseCatalog'

describe('release catalog version comparison', () => {
  it('compares semantic versions and pre-releases', () => {
    expect(compareVersions('v0.1.2', '0.1.1')).toBe(1)
    expect(compareVersions('0.1.1', 'v0.1.2')).toBe(-1)
    expect(compareVersions('0.1.1', '0.1.1')).toBe(0)
    expect(compareVersions('0.2.0', '0.1.9')).toBe(1)
    expect(compareVersions('0.1.1', '0.1.1-dev.9')).toBe(1)
    expect(compareVersions('0.1.0-dev.9', '0.1.0-dev.8')).toBe(1)
    expect(compareVersions('0.1.0-dev.10', '0.1.0-dev.9')).toBe(1)
    expect(compareVersions(undefined, '0.1.0')).toBe(-1)
  })
})
