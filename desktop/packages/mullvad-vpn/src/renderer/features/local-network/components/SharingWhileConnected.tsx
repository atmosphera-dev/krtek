import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { colors } from '../../../lib/foundations';
import { formatHtml } from '../../../lib/html-formatter';
import {
  Group,
  MaterialIcon,
  Note,
  PlainHeading,
  RowButton,
  RowContent,
  Section,
  SettingSwitchRow,
} from '../../../lib/krtek';
import { useAllowLan } from '../../lan-sharing/hooks';

const StyledWarning = styled(Note)({
  '& > *': {
    color: colors.ink,
    fontWeight: 600,
  },
});

const StyledDetails = styled.div({
  padding: '10px 16px',
});

const StyledRangesTitle = styled(Note)({
  marginTop: '12px',
  fontWeight: 600,
});

const privateRanges = [
  '10.0.0.0/8',
  '172.16.0.0/12',
  '192.168.0.0/16',
  '169.254.0.0/16',
  'fe80::/10',
  'fc00::/7',
];

// Mullvad's own local network sharing, which is separate from the rules.
export function SharingWhileConnected() {
  const { allowLan, setAllowLan } = useAllowLan();

  return (
    <>
      <Section>
        <PlainHeading>
          {messages.pgettext('local-network-rules-feature', 'Sharing while connected')}
        </PlainHeading>
        <Note>
          {messages.pgettext(
            'local-network-rules-feature',
            'Use local file sharing, printing, media streaming and device discovery while connected to Mullvad.',
          )}
        </Note>
        <StyledWarning>
          {formatHtml(
            messages.pgettext(
              'local-network-rules-feature',
              '<b>It can reduce your anonymity</b> by making your device visible to others. Avoid it on public or untrusted networks.',
            ),
          )}
        </StyledWarning>
      </Section>
      <HowItWorks />
      <Group>
        <SettingSwitchRow
          title={messages.pgettext('local-network-rules-feature', 'Bypass while connected')}
          checked={allowLan}
          onChange={setAllowLan}
          data-testid="bypass-switch"
        />
      </Group>
    </>
  );
}

function HowItWorks() {
  const detailsId = React.useId();
  const [open, setOpen] = React.useState(false);
  const toggle = React.useCallback(() => setOpen((open) => !open), []);

  return (
    <Group>
      <RowButton type="button" aria-expanded={open} aria-controls={detailsId} onClick={toggle}>
        <RowContent
          icon="info"
          title={messages.pgettext('local-network-rules-feature', 'How it works')}>
          <MaterialIcon name={open ? 'keyboard-arrow-up' : 'keyboard-arrow-down'} />
        </RowContent>
      </RowButton>
      <StyledDetails id={detailsId} hidden={!open}>
        <Note>
          {messages.pgettext(
            'local-network-rules-feature',
            'The connected bypass allows local multicast and broadcast traffic, and traffic to and from private IP ranges, to bypass the Mullvad tunnel.',
          )}
        </Note>
        <StyledRangesTitle $color="ink">
          {messages.pgettext('local-network-rules-feature', 'Private IP ranges')}
        </StyledRangesTitle>
        {privateRanges.map((range) => (
          <Note key={range}>{range}</Note>
        ))}
      </StyledDetails>
    </Group>
  );
}
