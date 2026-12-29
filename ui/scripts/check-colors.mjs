// 硬编码色门禁：除 tokens.css 外，样式与组件中不得新增字面颜色值。
// 存量（基线）记录在 scripts/style-debt.json，只能减少不能增加。
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../src/', import.meta.url))
const debtFile = fileURLToPath(new URL('./style-debt.json', import.meta.url))
const colorPattern = /#(?:[0-9a-fA-F]{3,8})\b|rgba?\([^)]*\)|hsla?\([^)]*\)/g
const skip = new Set(['tokens.css'])

function walk(dir, out = []) {
  for (const item of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, item.name)
    if (item.isDirectory()) walk(full, out)
    else if (/\.(css|vue)$/.test(item.name)) out.push(full)
  }
  return out
}

const counts = {}
for (const file of walk(root)) {
  const rel = path.relative(root, file).replace(/\\/g, '/')
  if (skip.has(rel)) continue
  const text = fs.readFileSync(file, 'utf8')
  const hits = text.match(colorPattern) || []
  if (hits.length) counts[rel] = hits.length
}

const budget = JSON.parse(fs.readFileSync(debtFile, 'utf8'))
const errors = []
for (const [file, count] of Object.entries(counts)) {
  const allowed = budget[file] ?? 0
  if (count > allowed) errors.push(`${file}: 字面颜色 ${count} 处，超过基线 ${allowed}（请改用 var(--token)）`)
}
if (errors.length) {
  console.error(errors.join('\n'))
  process.exit(1)
}
const total = Object.values(counts).reduce((sum, value) => sum + value, 0)
const baseline = Object.values(budget).reduce((sum, value) => sum + value, 0)
console.log(`colors: ${total} 处字面颜色（基线 ${baseline}，仅 tokens.css 允许新增调色板）`)
