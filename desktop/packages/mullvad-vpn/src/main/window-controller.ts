import { BrowserWindow, Display, screen, Tray, WebContents } from 'electron';

import { IWindowShapeParameters } from '../shared/ipc-types';
import { Scheduler } from '../shared/scheduler';
import {
  defaultWindowSize,
  fitWindowBounds,
  fitWindowSize,
  reactionToChange,
  Size,
} from '../shared/window-size';
import { IpcMainEventChannel } from './ipc-event-channel';
import { isWindows11OrNewer } from './platform-version';
import { WindowStateStore } from './window-state';

const SAVE_WINDOW_STATE_DELAY = 500;
const WINDOW_SETTLE_DELAY = 500;

interface IPosition {
  x: number;
  y: number;
}

interface IWindowPositioning {
  getPosition(window: BrowserWindow): IPosition;
  getWindowShapeParameters(window: BrowserWindow): IWindowShapeParameters;
}

export interface WindowControllerDelegate {
  getTrayBounds: Tray['getBounds'];
  isUnpinnedWindow(): boolean;
}

class StandaloneWindowPositioning implements IWindowPositioning {
  public getPosition(window: BrowserWindow): IPosition {
    const windowBounds = window.getContentBounds();
    const workArea = screen.getDisplayMatching(windowBounds).workArea;
    const { x, y } = fitWindowBounds(windowBounds, workArea);

    return { x, y };
  }

  public getWindowShapeParameters(_window: BrowserWindow): IWindowShapeParameters {
    return {};
  }
}

class AttachedToTrayWindowPositioning implements IWindowPositioning {
  constructor(private delegate: WindowControllerDelegate) {}

  public getPosition(window: BrowserWindow): IPosition {
    const windowBounds = window.getBounds();
    const trayBounds = this.delegate.getTrayBounds();

    const activeDisplay = screen.getDisplayNearestPoint({
      x: trayBounds.x,
      y: trayBounds.y,
    });
    const workArea = activeDisplay.workArea;
    const placement = this.getTrayPlacement();
    const maxX = workArea.x + workArea.width - windowBounds.width;
    const maxY = workArea.y + workArea.height - windowBounds.height;

    const margin = this.getWindowMargin();

    let x = 0;
    let y = 0;

    switch (placement) {
      case 'top':
        x = trayBounds.x + (trayBounds.width - windowBounds.width) * 0.5;
        y = workArea.y + margin;
        break;

      case 'bottom':
        x = trayBounds.x + (trayBounds.width - windowBounds.width) * 0.5;
        y = workArea.y + workArea.height - windowBounds.height - margin;
        break;

      case 'left':
        x = workArea.x + margin;
        y = trayBounds.y + (trayBounds.height - windowBounds.height) * 0.5;
        break;

      case 'right':
        x = workArea.width - windowBounds.width - margin;
        y = trayBounds.y + (trayBounds.height - windowBounds.height) * 0.5;
        break;

      case 'none':
        x = workArea.x + (workArea.width - windowBounds.width);
        y = workArea.y + (workArea.height - windowBounds.height);
        break;
    }

    x = Math.min(Math.max(x, workArea.x), maxX);
    y = Math.min(Math.max(y, workArea.y), maxY);

    return {
      x: Math.round(x),
      y: Math.round(y),
    };
  }

  public getWindowShapeParameters(window: BrowserWindow): IWindowShapeParameters {
    const trayBounds = this.delegate.getTrayBounds();
    const windowBounds = window.getBounds();
    const arrowPosition = trayBounds.x - windowBounds.x + trayBounds.width * 0.5;
    return {
      arrowPosition,
    };
  }

  private getTrayPlacement() {
    switch (process.platform) {
      case 'darwin':
        // macOS has menubar always placed at the top
        return 'top';

      case 'win32': {
        // taskbar occupies some part of the screen excluded from work area
        const primaryDisplay = screen.getPrimaryDisplay();
        const displaySize = primaryDisplay.size;
        const workArea = primaryDisplay.workArea;

        if (workArea.width < displaySize.width) {
          return workArea.x > 0 ? 'left' : 'right';
        } else if (workArea.height < displaySize.height) {
          return workArea.y > 0 ? 'top' : 'bottom';
        } else {
          return 'none';
        }
      }

      default:
        return 'none';
    }
  }

  private getWindowMargin() {
    if (isWindows11OrNewer()) {
      // Tray applications are positioned approximately 10px from the tray in Windows 11.
      return 10;
    } else if (process.platform === 'darwin') {
      return 5;
    } else {
      return 0;
    }
  }
}

export default class WindowController {
  private windowValue: BrowserWindow;
  private webContentsValue: WebContents;
  private windowPositioning: IWindowPositioning;

  private windowPositioningScheduler = new Scheduler();
  private windowStateScheduler = new Scheduler();
  private windowSettleScheduler = new Scheduler();

  get window(): BrowserWindow | undefined {
    return this.windowValue.isDestroyed() ? undefined : this.windowValue;
  }

  get webContents(): WebContents | undefined {
    return this.webContentsValue.isDestroyed() ? undefined : this.webContentsValue;
  }

  constructor(
    private delegate: WindowControllerDelegate,
    windowValue: BrowserWindow,
    private windowState: WindowStateStore,
  ) {
    this.windowValue = windowValue;
    this.webContentsValue = windowValue.webContents;
    this.windowPositioning = delegate.isUnpinnedWindow()
      ? new StandaloneWindowPositioning()
      : new AttachedToTrayWindowPositioning(delegate);

    this.installDisplayMetricsHandler();
    this.installHideHandler();
    this.installWindowStateHandler();
  }

  public show(whenReady = true) {
    if (whenReady) {
      this.executeWhenWindowIsReady(() => this.showImmediately());
    } else {
      this.showImmediately();
    }
  }

  public hide() {
    this.saveChangedWindowState();
    this.window?.hide();
  }

  public toggle() {
    if (this.window?.isVisible()) {
      this.hide();
    } else {
      this.show();
    }
  }

  public isVisible(): boolean {
    return this.window !== undefined && this.window.isVisible() && !this.window.isMinimized();
  }

  public updatePosition() {
    // A maximized window already has the size and position that the user wants.
    if (this.window && !this.window.isMaximized()) {
      const position = this.windowPositioning.getPosition(this.window);
      this.window.setContentBounds({ ...position, ...this.getCurrentContentSize() }, false);
    }

    this.notifyUpdateWindowShape();
  }

  public close() {
    if (this.window && !this.window.isDestroyed()) {
      this.saveChangedWindowState();
      this.window.webContents.closeDevTools();
      this.window.closable = true;
      this.window.close();
    }
  }

  // Saves a change that is still waiting to be saved.
  public saveChangedWindowState() {
    if (this.windowStateScheduler.isRunning) {
      this.windowStateScheduler.cancel();
      this.saveWindowState();
    }
  }

  // The size to open a window with. A window that is attached to the tray always has the same size.
  public static getContentSize(unpinnedWindow: boolean, windowState: WindowStateStore): Size {
    const primaryDisplay = screen.getPrimaryDisplay();
    if (!unpinnedWindow) {
      return addPinnedWindowOffset(fitWindowSize(defaultWindowSize, primaryDisplay.workArea));
    }

    const { position, width, height } = windowState.state;
    const display = position
      ? screen.getDisplayMatching({ ...position, width, height })
      : primaryDisplay;
    return fitWindowSize({ width, height }, display.workArea);
  }

  private getCurrentContentSize(): Size {
    const window = this.window;
    if (window && this.delegate.isUnpinnedWindow()) {
      const [width, height] = window.getContentSize();
      return fitWindowSize(
        { width, height },
        screen.getDisplayMatching(window.getContentBounds()).workArea,
      );
    }
    return WindowController.getContentSize(false, this.windowState);
  }

  // Remembers the size and position that the user gives the window.
  private installWindowStateHandler() {
    if (this.delegate.isUnpinnedWindow()) {
      // What happens right after the window is shown is not the user's doing.
      let restored = false;
      const onChange = () => {
        const isShown = this.window?.isVisible() ?? false;
        switch (reactionToChange(isShown, this.windowSettleScheduler.isRunning)) {
          case 'save':
            this.windowStateScheduler.schedule(
              () => this.saveWindowState(),
              SAVE_WINDOW_STATE_DELAY,
            );
            break;
          case 'restore':
            // Only once, since a tiling window manager insists on its own size.
            restored ||= this.restoreContentSize();
            break;
        }
      };

      this.window?.on('show', () => {
        restored = false;
        this.windowSettleScheduler.schedule(() => this.restoreContentSize(), WINDOW_SETTLE_DELAY);
      });
      this.window?.on('resize', onChange);
      this.window?.on('move', onChange);
    }
  }

  // Some systems only decide after a window is shown that they draw no title bar. Its height then goes
  // to the content, which would make the window grow every time it opens.
  private restoreContentSize(): boolean {
    const window = this.window;
    if (window && !window.isMaximized()) {
      const [currentWidth, currentHeight] = window.getContentSize();
      const { width, height } = WindowController.getContentSize(true, this.windowState);
      if (currentWidth !== width || currentHeight !== height) {
        window.setContentSize(width, height);
        return true;
      }
    }
    return false;
  }

  private saveWindowState() {
    const window = this.window;
    if (window && window.isVisible() && !window.isMinimized() && !window.isMaximized()) {
      const [width, height] = window.getContentSize();
      const [x, y] = window.getPosition();
      this.windowState.save({ width, height, position: { x, y } });
    }
  }

  private installHideHandler() {
    this.window?.addListener('hide', () => this.windowPositioningScheduler.cancel());
    this.window?.addListener('closed', () => {
      this.windowPositioningScheduler.cancel();
      this.windowStateScheduler.cancel();
      this.windowSettleScheduler.cancel();
    });
  }

  private showImmediately() {
    const window = this.window;

    // When running with unpinned window on Windows there's a bug that causes the app to become
    // wider if opened from minimized if the updated position is set before the window is opened.
    // Unfortunately the order can't always be changed since this would cause the Window to "jump"
    // in other scenarios.
    if (
      process.platform === 'win32' &&
      this.windowPositioning instanceof StandaloneWindowPositioning
    ) {
      window?.show();
      window?.focus();

      this.updatePosition();
    } else {
      this.updatePosition();

      window?.show();
      window?.focus();
    }
  }

  private notifyUpdateWindowShape() {
    if (this.window) {
      const shapeParameters = this.windowPositioning.getWindowShapeParameters(this.window);

      IpcMainEventChannel.window.notifyShape?.(shapeParameters);
    }
  }

  // Installs display event handlers to update the window position on any changes in the display or
  // workarea dimensions.
  private installDisplayMetricsHandler() {
    if (this.window) {
      screen.addListener('display-metrics-changed', this.onDisplayMetricsChanged);
      this.window.once('closed', () => {
        screen.removeListener('display-metrics-changed', this.onDisplayMetricsChanged);
      });
    }
  }

  private onDisplayMetricsChanged = (
    _event: Electron.Event,
    _display: Display,
    changedMetrics: string[],
  ) => {
    if (changedMetrics.includes('scaleFactor')) {
      IpcMainEventChannel.window.notifyScaleFactorChange?.();
    }

    if (changedMetrics.includes('workArea') && this.window?.isVisible()) {
      this.onWorkAreaSizeChange();
      if (process.platform === 'win32') {
        this.windowPositioningScheduler.schedule(() => this.onWorkAreaSizeChange(), 500);
      }
    }

    // On Linux and Windows, the window won't be properly rescaled back to it's original
    // size if the DPI scaling factor is changed.
    // https://github.com/electron/electron/issues/11050
    if (
      changedMetrics.includes('scaleFactor') &&
      (process.platform === 'win32' || process.platform === 'linux')
    ) {
      this.forceResizeWindow();
    }
  };

  private onWorkAreaSizeChange() {
    this.updatePosition();
  }

  private forceResizeWindow() {
    // The size that comes with the new scale factor is not one that the user chose.
    this.windowStateScheduler.cancel();
    const { width, height } = WindowController.getContentSize(
      this.delegate.isUnpinnedWindow(),
      this.windowState,
    );
    this.window?.setContentSize(width, height);
  }

  private executeWhenWindowIsReady(closure: () => void) {
    if (this.webContents?.isLoading() === false && this.webContents?.getURL() !== '') {
      closure();
    } else {
      this.webContents?.once('did-stop-loading', () => {
        closure();
      });
    }
  }
}

// On Windows a pinned window is 16px narrower and 8px lower than the bounds we set. Likely related to
// the following issue:
// https://github.com/electron/electron/issues/50783
// See also:
// https://github.com/electron/electron/issues/28777
// https://github.com/electron/electron/pull/51179
// https://github.com/electron/electron/pull/50706
function addPinnedWindowOffset({ width, height }: Size): Size {
  return process.platform === 'win32'
    ? { width: width + 16, height: height + 8 }
    : { width, height };
}
