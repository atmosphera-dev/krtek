import { messages } from '../../shared/gettext';
import { LocalNetworkStatus } from '../private-networks/types';
import {
  SystemNotification,
  SystemNotificationCategory,
  SystemNotificationProvider,
  SystemNotificationSeverityType,
} from './notification';

/** Traffic to WireGuard and local ranges can go out directly, although it should not. */
export class RangesUnprotectedNotificationProvider implements SystemNotificationProvider {
  public constructor(private status: Pick<LocalNetworkStatus, 'unprotected'>) {}

  public mayDisplay = () => this.status.unprotected !== undefined;

  public getSystemNotification(): SystemNotification {
    return {
      message: messages.pgettext(
        'notifications',
        'Private ranges are not protected. The system refused Krtek’s firewall rules.',
      ),
      // As serious as a failed kill switch, so the setting for notifications doesn't hide it.
      severity: SystemNotificationSeverityType.high,
      category: SystemNotificationCategory.rangesUnprotected,
    };
  }
}
