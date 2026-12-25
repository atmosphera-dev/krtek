import { ToolRouteKind } from '../../../../shared/private-networks/types';
import { MaterialIconName } from '../../../lib/krtek';

/** The same icons as in Android's ToolRouteSection.kt. */
export function routeIcon(kind: ToolRouteKind): MaterialIconName {
  switch (kind) {
    case 'wireguard':
    case 'mullvad':
    case 'mullvad-dns':
      return 'vpn-key';
    case 'local':
      return 'wifi';
    case 'direct':
    case 'system-dns':
      return 'language';
    case 'blocked':
      return 'block';
    case 'unknown':
      return 'device-hub';
  }
}
