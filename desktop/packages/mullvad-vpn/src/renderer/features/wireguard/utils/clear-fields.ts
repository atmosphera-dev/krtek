/** Removes what was typed or pasted from the page. */
export function clearFields(elements: object[]) {
  for (const element of elements) {
    if ('value' in element) {
      element.value = '';
    }
  }
}
