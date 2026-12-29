import { test, expect } from '@playwright/test'
import { installApiMock } from './api-mock'

// 03 §2 闸门四：8 页面 × 2 主题 × 3 视口。本文件先以 Chromium 建基线；
// WebKit 待 CI 安装后再启用（见 docs/03-UI统一样式保障方案.md）。
const PAGES = ['dashboard', 'proxies', 'profiles', 'config', 'rules', 'connections', 'logs', 'settings'] as const
const VIEWPORTS = [
  { name: 'desktop', width: 1080, height: 720 },
  { name: 'minimal', width: 800, height: 600 },
  { name: 'mobile', width: 390, height: 844 },
] as const
const THEMES = ['dark', 'light'] as const

test.beforeEach(async ({ page }) => {
  await installApiMock(page)
})

for (const theme of THEMES) {
  for (const viewport of VIEWPORTS) {
    for (const name of PAGES) {
      test(`visual ${name} ${theme} ${viewport.name}`, async ({ page }) => {
        await page.setViewportSize({ width: viewport.width, height: viewport.height })
        await page.addInitScript((value) => {
          localStorage.setItem('clash-manager.language.v1', 'zh-CN')
          document.documentElement.dataset.theme = value
        }, theme)
        await page.goto(`/#${name}`)
        await page.waitForLoadState('networkidle')
        await page.waitForTimeout(400)
        await expect(page).toHaveScreenshot(`${name}-${theme}-${viewport.name}.png`)
      })
    }
  }
}
