import { nativeImage } from 'electron';
import jsQR from 'jsqr';

// Enough detail for a photo of a screen, and small enough to search quickly.
const MAX_SIDE = 1600;

export function readQrCode(picture: Buffer): Uint8Array | undefined {
  let image = nativeImage.createFromBuffer(picture);
  const { width, height } = image.getSize();
  if (image.isEmpty()) {
    return undefined;
  }
  if (Math.max(width, height) > MAX_SIDE) {
    image = image.resize(width >= height ? { width: MAX_SIDE } : { height: MAX_SIDE });
  }
  const size = image.getSize();
  const pixels = onWhite(image.toBitmap());
  try {
    const code = jsQR(pixels, size.width, size.height);
    return code ? Uint8Array.from(code.binaryData) : undefined;
  } finally {
    pixels.fill(0);
  }
}

/** Electron's pixels are premultiplied, so a transparent background would otherwise be black. */
export function onWhite(pixels: Uint8Array): Uint8ClampedArray {
  const opaque = new Uint8ClampedArray(pixels.length);
  for (let i = 0; i < pixels.length; i += 4) {
    const background = 255 - pixels[i + 3];
    opaque[i] = pixels[i] + background;
    opaque[i + 1] = pixels[i + 1] + background;
    opaque[i + 2] = pixels[i + 2] + background;
    opaque[i + 3] = 255;
  }
  return opaque;
}
