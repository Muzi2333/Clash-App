import { defineConfig } from '@playwright/test'

// 视觉回归：单一静态产物（vite build 后的 dist）在 Chromium 上遍历
// 8 个页面 × 2 主题 × 3 视口；基线存 tests/visual/__screenshots__/。
export default defineConfig({
  testDir: './tests/visual',
  testMatch: '**/*.spec.ts',
  // 字体栅格化 Windows / Linux 不同，基线按平台分文件（<名>-<平台>.png）；
  // CI 在 ubuntu 上比对 linux 基线，本机 Windows 比对 win32 基线。
  snapshotPathTemplate: '{testDir}/__screenshots__/{arg}-{platform}{ext}',
  timeout: 120_000,
  expect: {
    toHaveScreenshot: { maxDiffPixelRatio: 0.005, animations: 'disabled', caret: 'hide' },
  },
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://127.0.0.1:4173',
    colorScheme: 'dark',
    locale: 'zh-CN',
    timezoneId: 'Asia/Shanghai',
    reducedMotion: 'reduce',
  },
  webServer: {
    // 复用已有的 dist（本地/CI 都先执行 npm run build），只起静态服务。
    command: 'npx vite preview --host 127.0.0.1 --port 4173 --strictPort',
    url: 'http://127.0.0.1:4173',
    reuseExistingServer: true,
    timeout: 60_000,
  },
  projects: [
    // 本机与 CI 都优先用系统 Chrome/Chromium；CI 里由 `npx playwright install chromium` 提供。
    { name: 'chromium', use: { browserName: 'chromium', channel: process.env.PW_CHANNEL || undefined } },
  ],
})
