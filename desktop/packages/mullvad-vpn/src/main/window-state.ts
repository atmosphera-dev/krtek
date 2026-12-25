import { app } from 'electron';
import fs from 'fs';
import path from 'path';

import log from '../shared/logging';
import { defaultWindowSize, minWindowSize, Size } from '../shared/window-size';

export interface WindowState extends Size {
  // Missing until the window has been shown, and on systems that don't tell where a window is.
  position?: { x: number; y: number };
}

// The size and position of the window from the last time. Anything that can't be used is ignored.
export function parseWindowState(contents: string): WindowState {
  let value: unknown;
  try {
    value = JSON.parse(contents);
  } catch {
    return defaultWindowSize;
  }

  if (!isRecord(value) || !isInteger(value.width) || !isInteger(value.height)) {
    return defaultWindowSize;
  }

  const state: WindowState = {
    width: Math.max(value.width, minWindowSize.width),
    height: Math.max(value.height, minWindowSize.height),
  };
  const position = value.position;
  return isRecord(position) && isInteger(position.x) && isInteger(position.y)
    ? { ...state, position: { x: position.x, y: position.y } }
    : state;
}

export class WindowStateStore {
  private value?: WindowState;

  public get state(): WindowState {
    this.value ??= this.load();
    return this.value;
  }

  public save(state: WindowState) {
    this.value = state;
    try {
      fs.writeFileSync(this.filePath(), JSON.stringify(state));
    } catch (e) {
      const error = e as Error;
      log.error(`Failed to save the window size: ${error.message}`);
    }
  }

  private load(): WindowState {
    try {
      return parseWindowState(fs.readFileSync(this.filePath(), 'utf8'));
    } catch {
      // There is no file the first time.
      return defaultWindowSize;
    }
  }

  private filePath() {
    return path.join(app.getPath('userData'), 'window-state.json');
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function isInteger(value: unknown): value is number {
  return Number.isInteger(value);
}
