import { messages } from '../../../../../../../../shared/gettext';
import { FlexColumn } from '../../../../../../../lib/components/flex-column';
import { FooterText } from '../footer-text';

// With Lockdown mode on, a stopped Mullvad VPN keeps blocking the internet, for Krtek too.
const COMMANDS = [
  'mullvad lockdown-mode set off',
  'sudo systemctl disable --now mullvad-daemon.service',
  'sudo systemctl enable --now krtek-daemon.service',
];

export function MullvadRunningFooter() {
  return (
    <FlexColumn gap="medium">
      <FooterText role="alert">
        {
          // TRANSLATORS: Message in launch view when Mullvad's own app is running on the computer,
          // TRANSLATORS: which keeps the Krtek system service from starting.
          messages.pgettext(
            'launch-view',
            'Mullvad VPN is running on this computer. Krtek and Mullvad VPN can’t run at the same time, so Krtek’s system service has not started.',
          )
        }
      </FooterText>
      <FooterText>
        {
          // TRANSLATORS: Message in launch view, followed by commands for the user to run.
          messages.pgettext('launch-view', 'To use Krtek, turn off Mullvad VPN’s system service:')
        }
      </FooterText>
      {COMMANDS.map((command) => (
        <FooterText key={command}>
          <code>{command}</code>
        </FooterText>
      ))}
    </FlexColumn>
  );
}
