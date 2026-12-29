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

PNG_SIZES = [16, 24, 32, 48, 64, 128, 180, 256, 512, 1024]
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
ICNS_SIZES = [16, 32, 64, 128, 256, 512, 1024]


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

    print("PNG:", ", ".join(str(p.name) for p in pngs.values()))
    print("ICO:", ico_path.name, "frames:", ICO_SIZES)
    print("ICNS:", icns_path.name if icns_path.exists() else "skipped")


if __name__ == "__main__":
    main()
