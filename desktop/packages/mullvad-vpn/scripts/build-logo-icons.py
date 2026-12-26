#!/usr/bin/env python3
"""Creates the app icons for macOS and Windows, the notification icon and the logo in the app.

The source is `dist-assets/linux/icons`, which has Krtek's logo in all sizes and is used as is on
Linux. Both formats are containers for PNG files, so no other tools are needed.
"""

import base64
import shutil
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
DIST_ASSETS = ROOT / "dist-assets"
IMAGES = ROOT / "desktop/packages/mullvad-vpn/assets/images"

ICO_SIZES = [16, 32, 48, 64, 128, 256]
# Type and size in pixels. Some sizes exist twice, for normal and retina displays.
ICNS_TYPES = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
]


def icon_path(size):
    return DIST_ASSETS / f"linux/icons/{size}x{size}.png"


def create_ico(images):
    """`images` maps the size in pixels to the contents of the PNG file."""
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    for size, png in images.items():
        # 256 is written as 0
        header += struct.pack(
            "<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset
        )
        offset += len(png)
    return header + b"".join(images.values())


def create_icns(images):
    """`images` is a list of types and contents of PNG files."""
    body = b"".join(
        icon_type + struct.pack(">I", 8 + len(png)) + png for icon_type, png in images
    )
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def create_logo_svg(size, png):
    """The app only loads SVG files as images, so wrap the PNG file in one."""
    data = base64.b64encode(png).decode()
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}">
    <desc>Krtek</desc>
    <image width="{size}" height="{size}" href="data:image/png;base64,{data}"/>
</svg>
"""


def main():
    ico = create_ico({size: icon_path(size).read_bytes() for size in ICO_SIZES})
    (DIST_ASSETS / "icon.ico").write_bytes(ico)

    icns = create_icns([(t, icon_path(size).read_bytes()) for t, size in ICNS_TYPES])
    (DIST_ASSETS / "icon-macos.icns").write_bytes(icns)

    shutil.copyfile(icon_path(128), IMAGES / "icon-notification.png")
    (IMAGES / "logo-icon.svg").write_text(create_logo_svg(256, icon_path(256).read_bytes()))


if __name__ == "__main__":
    main()
