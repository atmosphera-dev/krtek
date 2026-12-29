import fs from 'fs/promises';

import { ImportError, maxImportBytes, Result } from '../../shared/private-networks/types';
import { isWellFormed } from '../../shared/private-networks/wifi-name';

const MAX_PICTURE_BYTES = 16 * 1024 * 1024;

const PICTURE_SIGNATURES = [
  [0x89, 0x50, 0x4e, 0x47],
  [0xff, 0xd8, 0xff],
];

export type ReadQrCode = (picture: Buffer) => Uint8Array | undefined;

/**
 * Reads a configuration from a file, or from a picture of its QR code. The caller clears the
 * returned bytes. The daemon decides whether they are a WireGuard configuration.
 */
export async function readImportFile(
  path: string,
  readQrCode: ReadQrCode,
): Promise<Result<Uint8Array, ImportError>> {
  let contents: Buffer | undefined;
  try {
    // Opening a pipe or a device could wait forever.
    if (!(await fs.stat(path)).isFile()) {
      return { type: 'error', error: 'file-unreadable' };
    }
    contents = await readAtMost(path, MAX_PICTURE_BYTES + 1);
    if (!isPicture(contents)) {
      return contents.length > maxImportBytes
        ? { type: 'error', error: 'input-too-large' }
        : { type: 'success', value: Uint8Array.from(contents) };
    }
    if (contents.length > MAX_PICTURE_BYTES) {
      return { type: 'error', error: 'picture-too-large' };
    }
    const configuration = readQrCode(contents);
    return configuration === undefined
      ? { type: 'error', error: 'no-qr-code' }
      : { type: 'success', value: configuration };
  } catch {
    return { type: 'error', error: 'file-unreadable' };
  } finally {
    contents?.fill(0);
  }
}

/** Pasted text as bytes. The caller clears them. */
export function readImportText(text: string): Result<Uint8Array, ImportError> {
  if (text.length > maxImportBytes) {
    return { type: 'error', error: 'input-too-large' };
  }
  if (!isWellFormed(text)) {
    return { type: 'error', error: 'invalid-input' };
  }
  const bytes = new TextEncoder().encode(text);
  if (bytes.length > maxImportBytes) {
    bytes.fill(0);
    return { type: 'error', error: 'input-too-large' };
  }
  return { type: 'success', value: bytes };
}

function isPicture(contents: Buffer): boolean {
  return PICTURE_SIGNATURES.some((signature) =>
    signature.every((byte, index) => contents[index] === byte),
  );
}

// Reads to the end instead of trusting the reported size, which some file systems leave at zero.
async function readAtMost(path: string, limit: number): Promise<Buffer> {
  const file = await fs.open(path, 'r');
  const chunks: Buffer[] = [];
  try {
    for (let length = 0; length < limit; ) {
      const chunk = Buffer.alloc(Math.min(maxImportBytes + 1, limit - length));
      chunks.push(chunk);
      const { bytesRead } = await file.read(chunk, 0, chunk.length);
      if (bytesRead === 0) {
        chunks.pop();
        break;
      }
      chunks[chunks.length - 1] = chunk.subarray(0, bytesRead);
      length += bytesRead;
    }
    return Buffer.concat(chunks);
  } finally {
    chunks.forEach((chunk) => chunk.fill(0));
    await file.close();
  }
}
