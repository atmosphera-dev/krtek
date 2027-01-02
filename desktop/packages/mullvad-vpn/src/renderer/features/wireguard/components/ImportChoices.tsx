import { sprintf } from 'sprintf-js';

import { strings } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { ActionRow, Group, Note, Section, SectionHeading } from '../../../lib/krtek';

interface ImportChoicesProps {
  disabled: boolean;
  /** Why no tunnel can be added, for example because this daemon can't do it yet. */
  unavailableText?: string;
  onPaste: () => void;
  onChooseFile: () => void;
  onEnterManually: () => void;
}

/** 3a */
export function ImportChoices({
  disabled,
  unavailableText,
  onPaste,
  onChooseFile,
  onEnterManually,
}: ImportChoicesProps) {
  return (
    <>
      <Note>
        {messages.pgettext(
          'wireguard-tunnel-feature',
          'No WireGuard tunnel yet. Add one from a configuration file, an Amnezia link, a QR code, or by hand.',
        )}
      </Note>
      <Section>
        <SectionHeading>
          {sprintf(
            // TRANSLATORS: The row on the main screen that opens the ways to add a tunnel.
            // TRANSLATORS: Available placeholders:
            // TRANSLATORS: %(wireguard)s - will be replaced with WireGuard
            messages.pgettext('home-view', 'Add %(wireguard)s tunnel'),
            { wireguard: strings.wireguard },
          )}
        </SectionHeading>
        <Group>
          <ActionRow
            icon="content-paste"
            title={messages.pgettext('wireguard-tunnel-feature', 'Paste configuration or link')}
            opensPage
            disabled={disabled}
            onClick={onPaste}
          />
          <ActionRow
            icon="description"
            title={messages.pgettext('wireguard-tunnel-feature', 'Choose .conf or .vpn file')}
            // New wording.
            subtitle={messages.pgettext('wireguard-tunnel-feature', 'Or a picture of a QR code')}
            opensPage
            disabled={disabled}
            onClick={onChooseFile}
          />
          <ActionRow
            icon="edit"
            title={messages.pgettext('wireguard-tunnel-feature', 'Enter manually')}
            opensPage
            disabled={disabled}
            onClick={onEnterManually}
          />
        </Group>
        {unavailableText && <Note role="status">{unavailableText}</Note>}
      </Section>
    </>
  );
}
