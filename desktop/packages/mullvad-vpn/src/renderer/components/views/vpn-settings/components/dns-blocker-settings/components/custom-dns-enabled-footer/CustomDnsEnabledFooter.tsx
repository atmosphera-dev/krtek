import { sprintf } from 'sprintf-js';

import { messages } from '../../../../../../../../shared/gettext';
import { Flex, Text } from '../../../../../../../lib/components';
import { formatHtml } from '../../../../../../../lib/html-formatter';
import { SteadyText } from '../../../../../../steady-text';

interface CustomDnsEnabledFooterProps {
  customDnsEnabled: boolean;
}

// Always has a text, and always of the same height. Otherwise the switch for custom DNS servers, which
// is below it, would move away from the mouse when it is clicked.
export function CustomDnsEnabledFooter({ customDnsEnabled }: CustomDnsEnabledFooterProps) {
  const customDnsFeatureName = messages.pgettext('vpn-settings-view', 'Use custom DNS server');

  // TRANSLATORS: This is displayed when the custom DNS setting is turned on which makes the block
  // TRANSLATORS: ads/trackers settings disabled. The text enclosed in "<b></b>" will appear bold.
  // TRANSLATORS: Available placeholders:
  // TRANSLATORS: %(customDnsFeatureName)s - The name displayed next to the custom DNS toggle.
  const blockingDisabledText = messages.pgettext(
    'vpn-settings-view',
    'Disable "%(customDnsFeatureName)s" below to activate these settings.',
  );

  const combinationText = messages.pgettext(
    'vpn-settings-view',
    'Attention: this setting cannot be used in combination with <b>%(customDnsFeatureName)s</b>',
  );

  return (
    <Flex padding={{ top: 'tiny', horizontal: 'medium' }}>
      <Text variant="labelTiny" color="whiteAlpha60">
        <SteadyText
          shown={customDnsEnabled ? 1 : 0}
          texts={[
            formatHtml(sprintf(combinationText, { customDnsFeatureName })),
            sprintf(blockingDisabledText, { customDnsFeatureName }),
          ]}
        />
      </Text>
    </Flex>
  );
}
