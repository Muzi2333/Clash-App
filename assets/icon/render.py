"""Render the Clash vector icon into multi-resolution PNG / ICO / ICNS assets."""
from io import BytesIO
from pathlib import Path
import shutil

from PIL import Image
from resvg_py import svg_to_bytes

HERE = Path(__file__).resolve().parent
SVG = HERE / "clash-icon.svg"
PNG_DIR = HERE / "png"
TAURI_ICONS = HERE.parent.parent / "platforms" / "windows" / "src-tauri" / "icons"
ANDROID_RES = HERE.parent.parent / "platforms" / "android" / "app" / "src" / "main" / "res"

PNG_SIZES = [16, 24, 32, 48, 64, 128, 180, 256, 512, 1024]
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
ICNS_SIZES = [16, 32, 64, 128, 256, 512, 1024]
# Android 传统 mipmap 密度 -> 48dp 画布的像素尺寸
ANDROID_MIPMAP = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
# Android adaptive icon 前景 108dp 画布（图标主体缩放到 66dp 安全区）
ANDROID_FOREGROUND = {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}
ANDROID_ADAPTIVE_SAFE_RATIO = 0.66


def small_svg(markup: str) -> str:
    """Bolder, wider-spaced geometry for <=32px so rings never merge."""
    markup = markup.replace('r="94" fill="none" stroke="#FFFFFF" stroke-width="22"',
                            'r="80" fill="none" stroke="#FFFFFF" stroke-width="30"')
    markup = markup.replace('rx="184" ry="128" fill="none" stroke="#FFFFFF" stroke-width="22"',
                            'rx="184" ry="138" fill="none" stroke="#FFFFFF" stroke-width="30"')
    markup = markup.replace('r="19" fill="#FFFFFF"', 'r="24" fill="#FFFFFF"')
    return markup


def render(markup: str, size: int) -> Image.Image:
    data = svg_to_bytes(svg_string=markup, width=size, height=size)
    return Image.open(BytesIO(data)).convert("RGBA")


def main() -> None:
    markup = SVG.read_text(encoding="utf-8")
    compact = small_svg(markup)
    PNG_DIR.mkdir(parents=True, exist_ok=True)
    TAURI_ICONS.mkdir(parents=True, exist_ok=True)

    pngs: dict[int, Path] = {}
    for size in PNG_SIZES:
        out = PNG_DIR / f"icon-{size}.png"
        img = render(compact if size <= 32 else markup, size)
        img.save(out, format="PNG", optimize=True)
        pngs[size] = out

    # Windows ICO with per-size PNG frames (Vista+), including 256px.
    ico_path = HERE / "icon.ico"
    master = Image.open(pngs[max(ICO_SIZES)]).convert("RGBA")
    master.save(
        ico_path,
        format="ICO",
        sizes=[(s, s) for s in ICO_SIZES],
    )
    shutil.copyfile(ico_path, TAURI_ICONS / "icon.ico")

    # macOS ICNS (Pillow writes all standard types).
    icns_path = HERE / "icon.icns"
    try:
        icns_frames = [Image.open(pngs[s]).convert("RGBA") for s in ICNS_SIZES]
        icns_frames[0].save(icns_path, format="ICNS")
    except Exception as exc:  # pragma: no cover - platform dependent
        print(f"ICNS export skipped: {exc}")

    # Convenience top-level copies.
    for size in (256, 512, 1024):
        shutil.copyfile(pngs[size], HERE / f"icon-{size}.png")

    render_android(markup, compact)

    print("PNG:", ", ".join(str(p.name) for p in pngs.values()))
    print("ICO:", ico_path.name, "frames:", ICO_SIZES)
    print("ICNS:", icns_path.name if icns_path.exists() else "skipped")


def render_android(markup: str, compact: str) -> None:
    """Android launcher icons from the same SVG as Windows/macOS."""
    for density, size in ANDROID_MIPMAP.items():
        out_dir = ANDROID_RES / f"mipmap-{density}"
        out_dir.mkdir(parents=True, exist_ok=True)
        img = render(compact if size <= 48 else markup, size)
        img.save(out_dir / "ic_launcher.png", format="PNG", optimize=True)

    for density, size in ANDROID_FOREGROUND.items():
        out_dir = ANDROID_RES / f"drawable-{density}"
        out_dir.mkdir(parents=True, exist_ok=True)
        # 108dp 画布：透明底 + 图标主体缩放到 66dp 安全区居中
        canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        box = int(round(size * ANDROID_ADAPTIVE_SAFE_RATIO))
        art = render(markup, box)
        offset = (size - box) // 2
        canvas.alpha_composite(art, (offset, offset))
        canvas.save(out_dir / "ic_launcher_foreground.png", format="PNG", optimize=True)

    print("Android mipmap:", ", ".join(f"{d}={s}" for d, s in ANDROID_MIPMAP.items()))
    print("Android foreground:", ", ".join(f"{d}={s}" for d, s in ANDROID_FOREGROUND.items()))


if __name__ == "__main__":
    main()
