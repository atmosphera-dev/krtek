import { ImportState } from '../../private-networks/utils/import-session';

/** The ways to add a tunnel that have a form of their own. */
export type ImportForm = 'paste' | 'manual';

export type ImportPage = ImportForm | 'file' | 'review';

/** Which page of an import is open, or undefined when none is running. */
export function getImportPage(
  form: ImportForm | undefined,
  { preview, failure }: Pick<ImportState, 'preview' | 'failure'>,
): ImportPage | undefined {
  if (preview) {
    return 'review';
  }
  // Only choosing a file can fail without a form.
  return form ?? (failure && 'file');
}
