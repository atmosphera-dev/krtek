import { RoutePath } from '../../../../shared/routes';

const baseRoutes: string[] = [RoutePath.main, RoutePath.launch];

// The top left corner shows Krtek on the screens that the app opens on, and Back on every other.
export function hasBackButton(pathname: string): boolean {
  return !baseRoutes.includes(pathname);
}

export interface BackKeyInput {
  key: string;
  // Alt, or Command on macOS.
  modifier: boolean;
  isComposing: boolean;
  defaultPrevented: boolean;
  dialogOpen: boolean;
}

export function isBackKey({
  key,
  modifier,
  isComposing,
  defaultPrevented,
  dialogOpen,
}: BackKeyInput): boolean {
  if (key === 'Escape') {
    // An open dialog closes itself, and input methods use Escape to cancel.
    return !dialogOpen && !isComposing && !defaultPrevented;
  }
  return modifier && (key === '[' || key === 'ArrowLeft');
}
