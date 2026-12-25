export type DropdownPlacement = 'below' | 'above';

/** Below, unless the menu only fits above. Without scrolling, the page stays under the mouse. */
export function dropdownPlacement(
  menuHeight: number,
  spaceBelow: number,
  spaceAbove: number,
): DropdownPlacement {
  return menuHeight > spaceBelow && menuHeight <= spaceAbove ? 'above' : 'below';
}

/** The part of the window that an element can be seen in. */
export function visibleArea(element: Element): { top: number; bottom: number } {
  for (let parent = element.parentElement; parent; parent = parent.parentElement) {
    if (['auto', 'scroll'].includes(getComputedStyle(parent).overflowY)) {
      return parent.getBoundingClientRect();
    }
  }
  return { top: 0, bottom: window.innerHeight };
}
