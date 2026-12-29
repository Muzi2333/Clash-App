# Clash 应用图标

双色极简版：深蓝 `#1348B8` 圆角方 + 纯白同心圆轨道环，无渐变。

- `clash-icon.svg`：矢量源（512×512 视图，跨平台通用）
- `render.py`：由 SVG 重出全套 PNG / ICO / ICNS，并同步到 `platforms/windows/src-tauri/icons/`
- `png/icon-*.png`：16 / 24 / 32 / 48 / 64 / 128 / 180 / 256 / 512 / 1024
- `icon.ico`：7 帧（16–256），Windows 窗口 / 托盘 / 安装器
- `icon.icns`：macOS 图标（Pillow 生成）
- `icon-{256,512,1024}.png`：顶层便捷副本

修改图标后执行：

```sh
python assets/icon/render.py
```

依赖：`pillow`、`resvg-py`。≤32px 自动使用简化几何（更粗线宽、更大环间距），保证小尺寸清晰。
