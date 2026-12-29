import { EventEmitter } from 'events';
import { describe, expect, it, vi } from 'vitest';

import { firstWindow } from '../e2e/utils';

vi.mock('playwright', () => ({ _electron: {} }));
vi.mock('@playwright/test', () => ({ expect: { extend: () => undefined } }));
vi.mock('../e2e/lib/path-helpers', () => ({}));

type App = Parameters<typeof firstWindow>[0];

describe('An app without a window', () => {
  const stdout = new EventEmitter();
  const stderr = new EventEmitter();
  const app = (open: () => Promise<unknown>) =>
    ({ process: () => ({ stdout, stderr }), firstWindow: open }) as unknown as App;

  it('should tell what the process has written', async () => {
    const open = () => {
      stdout.emit('data', Buffer.from('Starting\n'));
      stderr.emit('data', Buffer.from('GPU process is gone\n'));
      return Promise.reject(new Error('Timeout'));
    };
    await expect(firstWindow(app(open))).rejects.toThrow('Starting\nGPU process is gone');
    expect(stdout.listenerCount('data') + stderr.listenerCount('data')).toBe(0);
  });

  it('should give the window', async () => {
    const page = {};
    expect(await firstWindow(app(() => Promise.resolve(page)))).toBe(page);
  });
});
