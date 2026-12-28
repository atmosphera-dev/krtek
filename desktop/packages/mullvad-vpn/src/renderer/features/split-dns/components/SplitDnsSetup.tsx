import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { colors, krtekType } from '../../../lib/foundations';
import { ActionRow, Group, MaterialIcon } from '../../../lib/krtek';
import { useOpenFromShell } from '../../shell/hooks';

const StyledSetup = styled.div({
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  gap: '8px',
  margin: 'auto 0',
  padding: '0 16px 48px',
  textAlign: 'center',
});

const StyledTitle = styled.h2(krtekType.pageTitle, {
  marginTop: '8px',
  color: colors.ink,
});

const StyledText = styled.p(krtekType.body, {
  marginBottom: '12px',
  color: colors.value,
});

const StyledGroup = styled(Group)({
  alignSelf: 'stretch',
});

interface SplitDnsSetupProps {
  /** Split DNS was set up, but what it used is gone. */
  repairing: boolean;
  onAddRule: () => void;
}

// Shown while there is neither a tunnel nor a rule to send the questions through.
export function SplitDnsSetup({ repairing, onAddRule }: SplitDnsSetupProps) {
  const importTunnel = useOpenFromShell(RoutePath.wireGuardSettings);

  return (
    <StyledSetup data-testid="split-dns-setup">
      <MaterialIcon name="storage" size={48} color={colors.hatYellow} />
      <StyledTitle>{messages.pgettext('split-dns-feature', 'Set up a connection')}</StyledTitle>
      <StyledText>
        {repairing
          ? messages.pgettext(
              'split-dns-feature',
              'Your saved Split DNS settings need a connection.',
            )
          : messages.pgettext(
              'split-dns-feature',
              'Split DNS needs a WireGuard tunnel or a local network rule first.',
            )}
      </StyledText>
      <StyledGroup>
        <ActionRow
          icon="vpn-key"
          title={messages.pgettext('split-dns-feature', 'Import WireGuard tunnel')}
          opensPage
          onClick={importTunnel}
        />
        <ActionRow
          icon="account-tree"
          title={messages.pgettext('split-dns-feature', 'Add local network rule')}
          opensPage
          onClick={onAddRule}
        />
      </StyledGroup>
    </StyledSetup>
  );
}
