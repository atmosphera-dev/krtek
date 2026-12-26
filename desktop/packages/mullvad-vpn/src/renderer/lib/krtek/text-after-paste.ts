/** What a field contains after pasting, with line breaks in the form `\n` and none at the ends. */
export function textAfterPaste(
  text: string,
  pasted: string,
  selectionStart: number | null,
  selectionEnd: number | null,
): string {
  const start = selectionStart ?? text.length;
  const end = selectionEnd ?? start;
  return text.slice(0, start) + pasted.trim().replace(/[\r\n]+/g, '\n') + text.slice(end);
}
