/** A text field in a list. Its ID keeps the focus in place when another row is removed. */
export interface Row {
  id: string;
  text: string;
}

export function createRow(text = ''): Row {
  return { id: crypto.randomUUID(), text };
}

/** Changes one row. More than one value, from pasting a list, adds rows after it. */
export function replaceRow(rows: Row[], id: string, [first, ...rest]: string[]): Row[] {
  return rows.flatMap((row) =>
    row.id === id ? [{ ...row, text: first ?? '' }, ...rest.map(createRow)] : [row],
  );
}

export function removeRow<R extends Row>(rows: R[], id: string): R[] {
  return rows.filter((row) => row.id !== id);
}

/** Empty rows are only there to be typed in. */
export function rowTexts(rows: Row[]): string[] {
  return rows.map((row) => row.text).filter((text) => text !== '');
}

/** Splits pasted ranges, and leaves a single one exactly as typed. */
export function splitRanges(input: string): string[] {
  return /[,\n]/.test(input) ? input.split(/[,\n]/).map((text) => text.trim()) : [input];
}
