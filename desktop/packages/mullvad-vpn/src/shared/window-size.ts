export interface Size {
  width: number;
  height: number;
}

export interface Rectangle extends Size {
  x: number;
  y: number;
}

// Sizes of the window's content, without the title bar.
export const defaultWindowSize: Size = { width: 800, height: 640 };
export const minWindowSize: Size = { width: 640, height: 480 };

// The largest size that fits the screen, but never smaller than the smallest window.
export function fitWindowSize(size: Size, available: Size): Size {
  return {
    width: Math.max(Math.min(size.width, available.width), minWindowSize.width),
    height: Math.max(Math.min(size.height, available.height), minWindowSize.height),
  };
}

// Moves and shrinks a window as little as needed to have all of it on the screen.
export function fitWindowBounds(bounds: Rectangle, workArea: Rectangle): Rectangle {
  const { width, height } = fitWindowSize(bounds, workArea);
  const maxX = workArea.x + workArea.width - width;
  const maxY = workArea.y + workArea.height - height;

  return {
    x: Math.max(Math.min(bounds.x, maxX), workArea.x),
    y: Math.max(Math.min(bounds.y, maxY), workArea.y),
    width,
    height,
  };
}

// What to do when the window has another size or place. Only a window that has been shown for a while
// is changed by the user. Before that the system moves it, and can count a title bar as content.
export function reactionToChange(
  isShown: boolean,
  isSettling: boolean,
): 'save' | 'restore' | 'ignore' {
  if (!isShown) {
    return 'ignore';
  }
  return isSettling ? 'restore' : 'save';
}
