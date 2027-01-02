import { messages } from '../../../../shared/gettext';
import { AutoConnectSetting } from '../../../features/client/components';
import { Page } from '../../../features/shell';
import { LockdownModeSetting } from '../../../features/tunnel/components';
import { useAccountStatus } from '../../../redux/hooks';

// Lockdown mode also matters without Mullvad, so only connecting to it needs an account.
export function AutoConnectView() {
  const { status } = useAccountStatus();

  return (
    <Page title={messages.gettext('Auto-connect & Lockdown mode')}>
      <AutoConnectSetting position="solo" disabled={status.type !== 'ok'} />
      <LockdownModeSetting position="solo" />
    </Page>
  );
}
