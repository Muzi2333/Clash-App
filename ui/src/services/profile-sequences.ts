import { t, getLocale } from './i18n'
import { parseDocument, stringify } from 'yaml'

export type SequenceKind = 'rules' | 'proxies' | 'groups'
export type NamedEntry = Record<string, unknown> & { name: string; type: string }
export type SequenceEntry = string | NamedEntry
export interface SequenceExtension { prepend: SequenceEntry[]; append: SequenceEntry[]; delete: string[]; include?: string[]; exclude?: string[]; [key: string]: unknown }
export interface SequenceEditorData { content: string; customized: boolean; base: Record<string, unknown>; sequences: Record<SequenceKind, string>; warning?: string }
export const emptySequence = (): SequenceExtension => ({ prepend: [], append: [], delete: [], include: [], exclude: [] })
export function isNamed(value: unknown): value is NamedEntry {
  return Boolean(value && typeof value === 'object' && !Array.isArray(value) && typeof (value as NamedEntry).name === 'string' && typeof (value as NamedEntry).type === 'string')
}
export function parseSequence(content: string, kind: SequenceKind): SequenceExtension {
  const doc = parseDocument(content, { uniqueKeys: true })
  if (doc.errors.length) throw new Error('YAML 格式错误：' + doc.errors[0]!.message)
  const value: unknown = doc.toJS({ maxAliasCount: 50 })
  if (value === null || value === undefined) return emptySequence()
  if (typeof value !== 'object' || Array.isArray(value)) throw new Error('增强配置必须包含 prepend、append、delete 列表')
  const record = value as Record<string, unknown>
  for (const key of ['prepend', 'append', 'delete']) {
    if (record[key] === undefined || record[key] === null) record[key] = []
    if (!Array.isArray(record[key])) throw new Error(`${key} 必须是列表`)
  }
  for (const key of ['prepend', 'append'] as const) {
    if ((record[key] as unknown[]).some(item => kind === 'rules' ? typeof item !== 'string' : !isNamed(item) || !item.name.trim() || !item.type.trim())) {
      throw new Error(kind === 'rules' ? `${key} 中的规则必须是字符串` : `${key} 中的条目必须包含 name 和 type；请在高级模式修正`)
    }
  }
  if ((record.delete as unknown[]).some(item => typeof item !== 'string')) throw new Error('delete 中的条目必须是规则文本或名称')
  if (kind === 'proxies') {
    for (const key of ['include', 'exclude'] as const) {
      if (record[key] === undefined || record[key] === null) record[key] = []
      if (!Array.isArray(record[key]) || (record[key] as unknown[]).some(item => typeof item !== 'string')) throw new Error(`${key} 必须是关键词列表`)
    }
  }
  return record as SequenceExtension
}

// 解析一行一个关键词的文本（去空、去重，保持顺序）。
export function parseKeywords(text: string): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const line of text.split(/\r?\n/)) {
    const value = line.trim()
    if (!value || seen.has(value)) continue
    seen.add(value)
    out.push(value)
  }
  return out
}
export const serializeKeywords = (items: string[] | undefined): string => (items ?? []).join('\n')
export const serializeSequence = (value: SequenceExtension): string => stringify(value, { lineWidth: 0 })
export const entryIdentity = (item: SequenceEntry): string => typeof item === 'string' ? item : item.name
// Editor data comes from JSON. Detach nested fields as well as member arrays.
export function copyGroup(item: NamedEntry, unavailable: Iterable<string>, suffix: string): NamedEntry {
  const occupied = new Set(unavailable), stem = `${item.name}-${suffix}`
  let name = stem, number = 2
  while (occupied.has(name)) name = `${stem}-${number++}`
  return { ...JSON.parse(JSON.stringify(item)) as NamedEntry, name }
}
// Update only the supplied originals; retain unrelated exclusions and custom additions.
export function setOriginalExclusions(model: SequenceExtension, base: SequenceEntry[], excluded: boolean): SequenceExtension {
  const identities = new Set(base.map(entryIdentity))
  return { ...model, delete: excluded ? [...new Set([...model.delete, ...identities])] : model.delete.filter(identity => !identities.has(identity)) }
}
export const baseEntries = (base: Record<string, unknown>, kind: SequenceKind): SequenceEntry[] => {
  const list = base[kind === 'groups' ? 'proxy-groups' : kind]
  if (!Array.isArray(list)) return []
  return list.filter((value): value is SequenceEntry => kind === 'rules' ? typeof value === 'string' : isNamed(value))
}
export function effectiveEntries(base: SequenceEntry[], model: SequenceExtension): SequenceEntry[] {
  const deleted = new Set(model.delete)
  return [...model.prepend, ...base.filter(item => !deleted.has(entryIdentity(item))), ...model.append]
}
// Logical rule operands contain commas inside parentheses.
export function ruleParts(rule: string): string[] {
  const result: string[] = []; let depth = 0, start = 0
  for (let index = 0; index < rule.length; index++) {
    const char = rule[index]
    if (char === '(') depth++
    if (char === ')') depth--
    if (char === ',' && depth === 0) { result.push(rule.slice(start, index)); start = index + 1 }
  }
  result.push(rule.slice(start)); return result
}
export const ruleTypes = ['DOMAIN', 'DOMAIN-SUFFIX', 'DOMAIN-KEYWORD', 'DOMAIN-REGEX', 'GEOSITE', 'GEOIP', 'SRC-GEOIP', 'IP-ASN', 'SRC-IP-ASN', 'IP-CIDR', 'IP-CIDR6', 'SRC-IP-CIDR', 'IP-SUFFIX', 'SRC-IP-SUFFIX', 'SRC-PORT', 'DST-PORT', 'IN-PORT', 'DSCP', 'PROCESS-NAME', 'PROCESS-PATH', 'PROCESS-NAME-REGEX', 'PROCESS-PATH-REGEX', 'NETWORK', 'UID', 'IN-TYPE', 'IN-USER', 'IN-NAME', 'SUB-RULE', 'RULE-SET', 'AND', 'OR', 'NOT', 'MATCH']
export function makeRule(type: string, payload: string, policy: string, noResolve = false): string {
  payload = payload.trim(); policy = policy.trim()
  if (!ruleTypes.includes(type) || !policy || policy.includes(',')) throw new Error('请选择规则类型和有效的代理策略')
  if (type !== 'MATCH' && !payload) throw new Error('请填写规则内容')
  if (!['AND', 'OR', 'NOT'].includes(type) && payload.includes(',')) throw new Error('规则内容不能包含逗号，复杂规则请使用高级模式')
  if (['AND', 'OR', 'NOT'].includes(type) && (!payload.startsWith('(') || ruleParts(payload).length !== 1 || [...payload].reduce((depth, char) => depth + (char === '(' ? 1 : char === ')' ? -1 : 0), 0) !== 0)) throw new Error('逻辑规则的括号不完整')
  if (type === 'NETWORK' && !['tcp', 'udp'].includes(payload.toLowerCase())) throw new Error('网络类型只能是 tcp 或 udp')
  if (['UID', 'IP-ASN', 'SRC-IP-ASN', 'DSCP'].includes(type) && !/^\d+$/.test(payload)) throw new Error('规则内容必须是非负整数')
  if (['SRC-PORT', 'DST-PORT', 'IN-PORT'].includes(type) && !payload.split('/').every(part => { const ends = part.split('-').map(Number); return ends.length <= 2 && ends.every(port => Number.isInteger(port) && port >= 1 && port <= 65535) && (ends.length === 1 || ends[0]! <= ends[1]!) })) throw new Error('端口需为 1–65535，可使用范围或 / 分隔')
  return [type, ...(type === 'MATCH' ? [] : [payload]), policy, ...(noResolve ? ['no-resolve'] : [])].join(',')
}
export function moveEntry(model: SequenceExtension, side: 'prepend' | 'append', index: number, delta: number): SequenceExtension {
  const list = [...model[side]], target = index + delta
  if (target < 0 || target >= list.length) return model
  ;[list[index], list[target]] = [list[target]!, list[index]!]
  return { ...model, [side]: list }
}

export type SequenceSource = 'prepend' | 'base' | 'append'
export type SequenceSourceFilter = 'all' | SequenceSource | 'deleted' | 'effective'
export interface SequenceRow { item: SequenceEntry; side: SequenceSource; index: number; order: number; key: string; deleted: boolean }
export function sequenceRows(base: SequenceEntry[], model: SequenceExtension): SequenceRow[] {
  const deleted = new Set(model.delete), rows: SequenceRow[] = []
  for (const side of ['prepend', 'base', 'append'] as const) {
    const entries = side === 'base' ? base : model[side]
    entries.forEach((item, index) => rows.push({ item, side, index, order: rows.length + 1, key: `${side}:${index}`, deleted: side === 'base' && deleted.has(entryIdentity(item)) }))
  }
  return rows
}
// 最终生效结果：前置全部 + 未被排除且通过黑白名单的订阅原始条目 + 后置全部（保持生效顺序）。
// 规则/代理组不支持关键词筛选，因此只排除 marked-deleted 的原始条目。
export function effectiveSequenceRows(rows: SequenceRow[], kind: SequenceKind, include: string[] = [], exclude: string[] = []): SequenceRow[] {
  return rows.filter(row => {
    if (row.side !== 'base') return true
    if (row.deleted) return false
    return kind !== 'proxies' || proxyKeywordVisible(entryIdentity(row.item), include, exclude)
  })
}
export type SequenceSortColumn = 'order' | 'title' | 'type' | 'detail' | 'source'
export interface SequenceColumnFilters { kind?: SequenceKind; type?: string; policy?: string; detail?: string }
export function sequenceEntryFields(item: SequenceEntry, kind: SequenceKind) {
  if (typeof item === 'string') {
    const parts = ruleParts(item), match = parts[0] === 'MATCH', policy = parts[match ? 1 : 2] || ''
    return { title: match ? t('所有其他流量') : parts[1] || item, type: parts[0] || '', policy, detail: policy }
  }
  return { title: item.name, type: item.type, policy: '', detail: kind === 'groups' ? groupMemberEntries(item).join(' ') : sequenceEntrySummary(item, kind) }
}
export function filterSequenceRows(rows: SequenceRow[], search: string, source: SequenceSourceFilter = 'all', filters: SequenceColumnFilters = {}): SequenceRow[] {
  const term = search.trim().toLocaleLowerCase()
  const detail = filters.detail?.trim().toLocaleLowerCase() || ''
  return rows.filter(row => {
    if (source !== 'all' && source !== 'effective' && !(source === 'deleted' ? row.deleted : row.side === source)) return false
    const fields = sequenceEntryFields(row.item, filters.kind || 'proxies')
    const text = typeof row.item === 'string' ? row.item : `${fields.title} ${fields.type} ${fields.detail}`
    return (!term || text.toLocaleLowerCase().includes(term)) && (!filters.type || fields.type === filters.type)
      && (!filters.policy || fields.policy === filters.policy) && (!detail || fields.detail.toLocaleLowerCase().includes(detail))
  })
}
// Sort a display copy; preserve original indices for mutations and matching priority.
export function sortSequenceRows(rows: SequenceRow[], kind: SequenceKind, column: SequenceSortColumn | null, direction: 'asc' | 'desc' = 'asc'): SequenceRow[] {
  if (!column) return [...rows]
  const collator = new Intl.Collator(getLocale(), { numeric: true, sensitivity: 'base' })
  const sourceOrder = { prepend: 0, base: 1, append: 2 }
  return rows.map(row => {
    const fields = sequenceEntryFields(row.item, kind)
    return { row, value: column === 'order' ? row.order : column === 'source' ? sourceOrder[row.side] : fields[column] }
  }).sort((a, b) => {
    const result = typeof a.value === 'number' && typeof b.value === 'number' ? a.value - b.value : collator.compare(String(a.value), String(b.value))
    return result * (direction === 'desc' ? -1 : 1) || a.row.order - b.row.order
  }).map(entry => entry.row)
}
export const ruleTypeLabels: Record<string, string> = {
  "DOMAIN": "匹配完整域名",
  "DOMAIN-SUFFIX": "匹配域名后缀",
  "DOMAIN-KEYWORD": "匹配域名关键字",
  "DOMAIN-REGEX": "匹配域名正则表达式",
  "GEOSITE": "匹配 GeoSite 内的域名",
  "GEOIP": "匹配 IP 所属国家代码",
  "SRC-GEOIP": "匹配来源 IP 所属国家代码",
  "IP-ASN": "匹配 IP 所属 ASN",
  "SRC-IP-ASN": "匹配来源 IP 所属 ASN",
  "IP-CIDR": "匹配 IP 地址范围",
  "IP-CIDR6": "匹配 IP 地址范围",
  "SRC-IP-CIDR": "匹配来源 IP 地址范围",
  "IP-SUFFIX": "匹配 IP 后缀范围",
  "SRC-IP-SUFFIX": "匹配来源 IP 后缀范围",
  "SRC-PORT": "匹配请求来源端口范围",
  "DST-PORT": "匹配请求目标端口范围",
  "IN-PORT": "匹配入站端口",
  "DSCP": "匹配 DSCP 标记",
  "PROCESS-NAME": "匹配进程名称",
  "PROCESS-PATH": "匹配完整进程路径",
  "PROCESS-NAME-REGEX": "正则匹配完整进程名称",
  "PROCESS-PATH-REGEX": "正则匹配完整进程路径",
  "NETWORK": "匹配 TCP/UDP",
  "UID": "匹配 Linux USER ID",
  "IN-TYPE": "匹配入站类型",
  "IN-USER": "匹配入站用户名",
  "IN-NAME": "匹配入站名称",
  "SUB-RULE": "匹配至子规则",
  "RULE-SET": "引用规则集合",
  "AND": "逻辑与",
  "OR": "逻辑或",
  "NOT": "逻辑非",
  "MATCH": "匹配所有请求",
}

// Table summaries expose routing metadata, never node credentials or full URIs.
export function sequenceEntrySummary(item: SequenceEntry, kind: SequenceKind): string {
  if (typeof item === 'string') { const parts = ruleParts(item); return parts[parts[0] === 'MATCH' ? 1 : 2] || '' }
  if (kind === 'proxies') {
    const server = typeof item.server === 'string' ? item.server : ''
    const port = typeof item.port === 'number' || typeof item.port === 'string' ? String(item.port) : ''
    return server ? `${server.includes(':') && !server.startsWith('[') ? `[${server}]` : server}${port ? `:${port}` : ''}` : '—'
  }
  const entries = groupMemberEntries(item)
  return entries.length ? entries.slice(0, 3).join(getLocale() === 'en-US' ? ', ' : '、') + (entries.length > 3 ? ` ${t('等 {arg0} 项', { arg0: entries.length })}` : '') : t('未配置成员')
}

// The detail list and compact summary share the same configured references and inclusion flags.
export function groupMemberEntries(item: NamedEntry): string[] {
  const entries = [
    ...(Array.isArray(item.proxies) ? item.proxies.filter((entry): entry is string => typeof entry === 'string') : []),
    ...(Array.isArray(item.use) ? item.use.filter((entry): entry is string => typeof entry === 'string').map(entry => t('集合：{arg0}', { arg0: entry })) : []),
  ]
  if (item['include-all'] === true) entries.unshift(t('全部节点与集合'))
  else {
    if (item['include-all-providers'] === true) entries.unshift(t('全部代理集合'))
    if (item['include-all-proxies'] === true) entries.unshift(t('全部节点'))
  }
  return entries
}

// 节点黑白名单的关键词匹配（与 Core configyaml/proxy_filter.go 语义保持一致，仅用于前端预览）：
//   - 关键词按字面量匹配、大小写不敏感、全角半角归一（NFKC）；
//   - 前缀 "!" 为否定；前缀 "re:" 为正则（编译失败按字面量）；
//   - include 非空时只保留命中项（正向 OR；否定命中即否决；全否定时除这些外全保留）；
//   - exclude 正向命中即排除；否定命中则受保护；
//   - prepend / append 手动添加的节点不参与关键词筛选。
export type ProxyKeywordRules = { include: string[]; exclude: string[] }
type CompiledRule = { literal?: string; pattern?: RegExp; negated: boolean }

function normalizeProxyText(value: string): string {
  return value.normalize('NFKC').toLowerCase()
}
function compileKeywordRules(keywords: string[]): CompiledRule[] {
  const seen = new Set<string>()
  const rules: CompiledRule[] = []
  for (const raw of keywords) {
    let text = raw.trim()
    if (!text) continue
    let negated = false
    if (text.startsWith('!')) { negated = true; text = text.slice(1).trim() }
    if (!text) continue
    const key = (negated ? '!' : '') + text.toLowerCase()
    if (seen.has(key)) continue
    seen.add(key)
    if (text.length >= 3 && text.slice(0, 3).toLowerCase() === 're:') {
      try { rules.push({ pattern: new RegExp(text.slice(3).trim(), 'i'), negated }); continue } catch { /* 退化为字面量 */ }
    }
    rules.push({ literal: normalizeProxyText(text), negated })
  }
  return rules
}
function ruleMatches(rule: CompiledRule, name: string): boolean {
  const normalized = normalizeProxyText(name)
  return rule.pattern ? rule.pattern.test(normalized) : normalized.includes(rule.literal ?? '')
}
export function proxyKeywordVisible(name: string, include: string[], exclude: string[]): boolean {
  if (!name) return true
  const includeRules = compileKeywordRules(include)
  const excludeRules = compileKeywordRules(exclude)
  if (includeRules.length) {
    const hasPositive = includeRules.some(rule => !rule.negated)
    let positiveHit = false
    let negatedHit = false
    for (const rule of includeRules) {
      if (!ruleMatches(rule, name)) continue
      if (rule.negated) negatedHit = true; else positiveHit = true
    }
    if (hasPositive) { if (!positiveHit || negatedHit) return false } else if (negatedHit) return false
  }
  let protectedNode = false
  let excluded = false
  for (const rule of excludeRules) {
    if (!ruleMatches(rule, name)) continue
    if (rule.negated) protectedNode = true; else excluded = true
  }
  return protectedNode || !excluded
}

// 计算节点黑白名单的预览结果：返回保留与排除的节点名（仅针对订阅原始节点）。
export function previewProxyKeywordFilter(baseNames: string[], manualNames: string[], include: string[], exclude: string[]) {
  const manual = new Set(manualNames)
  const kept: string[] = []
  const removed: string[] = []
  let baseKept = 0
  for (const name of baseNames) {
    if (manual.has(name) || proxyKeywordVisible(name, include, exclude)) { kept.push(name); if (!manual.has(name)) baseKept++ } else removed.push(name)
  }
  for (const name of manualNames) if (!baseNames.includes(name)) kept.push(name)
  const emptyWhitelist = include.filter(item => item.trim()).length > 0 && baseNames.length > 0 && baseKept === 0
  return { kept, removed, emptyWhitelist }
}
