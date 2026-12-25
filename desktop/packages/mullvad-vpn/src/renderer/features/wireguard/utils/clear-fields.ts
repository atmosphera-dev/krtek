/** Removes what was typed or pasted from the page. */
export function clearFields(elements: Iterable<object>) {
  for (const element of elements) {
    if ('value' in element) {
      element.value = '';
    }
  }
}
