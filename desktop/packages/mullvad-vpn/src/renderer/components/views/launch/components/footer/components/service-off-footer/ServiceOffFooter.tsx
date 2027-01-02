import { messages } from '../../../../../../../../shared/gettext';
import { FlexColumn } from '../../../../../../../lib/components/flex-column';
import { FooterText } from '../footer-text';

export function ServiceOffFooter() {
  return (
    <FlexColumn gap="medium">
      <FooterText role="alert">
        {
          // TRANSLATORS: Message in launch view when nobody has turned the system service on yet.
          // TRANSLATORS: Followed by a command for the user to run.
          messages.pgettext('launch-view', 'Krtek’s system service is off. To turn it on:')
        }
      </FooterText>
      <FooterText>
        <code>sudo systemctl enable --now krtek-daemon.service</code>
      </FooterText>
    </FlexColumn>
  );
}
