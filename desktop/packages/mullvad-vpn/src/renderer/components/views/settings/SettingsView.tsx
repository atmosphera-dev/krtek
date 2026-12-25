import { messages } from '../../../../shared/gettext';
import { QuitButton, SettingsGroups } from '../../../features/settings';
import { Page } from '../../../features/shell';

export function SettingsView() {
  return (
    <Page
      title={
        // TRANSLATORS: Title label in navigation bar
        messages.pgettext('settings-view', 'Settings')
      }>
      <SettingsGroups />
      <QuitButton />
    </Page>
  );
}
