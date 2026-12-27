import { strings } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { ImportError, ImportPreview } from '../../../../shared/private-networks/types';
import { importErrorText } from '../../private-networks/utils/texts';

/** Host and port. An IPv6 address needs brackets to tell them apart. */
export function endpointText({
  endpointHost: host,
  endpointPort: port,
}: Pick<ImportPreview, 'endpointHost' | 'endpointPort'>): string {
  return host.includes(':') && !host.startsWith('[') ? `[${host}]:${port}` : `${host}:${port}`;
}

/** The names of the protocols are the same in every language. */
export function protocolName({ amneziaWg }: Pick<ImportPreview, 'amneziaWg'>): string {
  return amneziaWg ? strings.amneziaWg : strings.wireguard;
}

/** Several values in one row, or that there are none. */
export function valuesText(values: string[]): string {
  return values.length > 0
    ? values.join(', ')
    : messages.pgettext('wireguard-tunnel-feature', 'None');
}

/** The settings that the daemon left out, each once. */
export function ignoredSettings({ ignored }: Pick<ImportPreview, 'ignored'>): string[] {
  return [...new Set(ignored.map(({ key }) => key))];
}

/** After these errors the daemon has dropped the import, so trying again can't work. */
export function reviewErrorText(
  failure: ImportError | undefined,
  errorText: string | undefined,
): string | undefined {
  return failure === 'preview-expired' || failure === 'policy-changed'
    ? importErrorText('preview-expired')
    : errorText;
}
