export type DropdownKeyAction =
  | { type: 'open' }
  | { type: 'close' }
  | { type: 'highlight'; index: number }
  | { type: 'select'; index: number };

/** The options can become fewer while the menu is open. */
export function highlightedOption(highlighted: number, count: number): number {
  return Math.max(Math.min(highlighted, count - 1), 0);
}

/** What a key does in a dropdown, or undefined for a key that isn't about it. */
export function dropdownKeyAction(
  key: string,
  open: boolean,
  highlighted: number,
  count: number,
): DropdownKeyAction | undefined {
  if (!open) {
    return ['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(key) ? { type: 'open' } : undefined;
  }
  switch (key) {
    case 'ArrowDown':
      return { type: 'highlight', index: Math.min(highlighted + 1, count - 1) };
    case 'ArrowUp':
      return { type: 'highlight', index: Math.max(highlighted - 1, 0) };
    case 'Home':
      return { type: 'highlight', index: 0 };
    case 'End':
      return { type: 'highlight', index: count - 1 };
    case 'Enter':
    case ' ':
      return { type: 'select', index: highlighted };
    case 'Escape':
      return { type: 'close' };
    default:
      return undefined;
  }
}
