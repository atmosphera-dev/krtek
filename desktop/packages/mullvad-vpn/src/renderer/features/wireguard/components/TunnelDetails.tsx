import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { WireGuardTunnel } from '../../../../shared/private-networks/types';
import { RoutePath } from '../../../../shared/routes';
import { colors } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import {
  ActionRow,
  Group,
  Note,
  Section,
  SettingSwitchRow,
  SwitchRow,
  TextAction,
  ValueRow,
} from '../../../lib/krtek';
import { useWireGuardTunnel } from '../../private-networks/hooks';
import { protocolName, valuesText } from '../utils';
import { useWireGuard } from '../WireGuardContext';
import { DeleteTunnelDialog } from './DeleteTunnelDialog';
import { InsetNote } from './InsetNote';

const StyledActions = styled.div({
  display: 'flex',
  gap: '16px',
});

// Two lines, so that the buttons below stay in place when the ranges are not protected.
const StyledScope = styled(InsetNote)({
  minHeight: '40px',
});

interface TunnelDetailsProps {
  tunnel: WireGuardTunnel;
  details: ReturnType<typeof useWireGuardTunnel>;
}

/** 3g, 3h, 3i and 3l. The same rows in every state; only their texts change. */
export function TunnelDetails({ tunnel, details }: TunnelDetailsProps) {
  const history = useHistory();
  const { canChange, canSwitch, setEnabled, setRouteThroughMullvad } = useWireGuard();
  const { status, statusText = '', conditionsRow, deleteSupport } = details;
  const [deleting, setDeleting] = React.useState(false);
  const [askedAbout, setAskedAbout] = React.useState(tunnel);

  const unprotected = tunnel.enabled && details.isUnprotected;
  const paused = tunnel.enabled && status?.state.type === 'paused';
  const canEdit = canChange && details.canChange;

  const toggle = React.useCallback(() => setEnabled(!tunnel.enabled), [setEnabled, tunnel.enabled]);
  const openConditions = React.useCallback(
    () => history.push(RoutePath.wireGuardAutoSwitch),
    [history],
  );
  const openSplitDns = React.useCallback(() => history.push(RoutePath.splitDns), [history]);
  const openRanges = React.useCallback(() => history.push(RoutePath.wireGuardRanges), [history]);
  const askToDelete = React.useCallback(() => {
    setAskedAbout(tunnel);
    setDeleting(true);
  }, [tunnel]);
  const closeDialog = React.useCallback(() => setDeleting(false), []);

  return (
    <>
      <Group>
        <SwitchRow
          title={messages.pgettext('wireguard-tunnel-feature', 'Use WireGuard tunnel')}
          subtitle={statusText}
          subtitleColor={unprotected ? colors.nosePink : paused ? colors.grassGreen : colors.value}
          checked={tunnel.enabled}
          disabled={!canSwitch}
          onToggle={toggle}
          data-testid="tunnel-enabled"
        />
      </Group>
      <Group>
        <SettingSwitchRow
          title={messages.pgettext('wireguard-tunnel-feature', 'Route through Mullvad')}
          help={messages.pgettext(
            'wireguard-tunnel-feature',
            'Send WireGuard traffic inside Mullvad. Pauses while Mullvad is off.',
          )}
          checked={tunnel.routeThroughMullvad}
          disabled={!canChange}
          onChange={setRouteThroughMullvad}
          data-testid="route-through-mullvad"
        />
      </Group>
      <Group>
        <ActionRow
          title={messages.pgettext('wireguard-tunnel-feature', 'Auto-switch conditions')}
          value={conditionsRow?.text ?? ''}
          valueColor={conditionsRow?.paused ? colors.grassGreen : undefined}
          opensPage
          disabled={!canEdit}
          onClick={openConditions}
          data-testid="auto-switch-row"
        />
      </Group>
      <Section>
        <Group>
          <ValueRow
            title={messages.pgettext('wireguard-tunnel-feature', 'Protocol')}
            value={protocolName(tunnel)}
            data-testid="protocol"
          />
          <ValueRow
            title={messages.pgettext('wireguard-tunnel-feature', 'Routed ranges')}
            value={valuesText(tunnel.routedPrefixes)}
            data-testid="routed-ranges"
          />
          <ActionRow
            icon="storage"
            title={messages.pgettext('wireguard-tunnel-feature', 'Split DNS')}
            value={details.splitDnsText}
            opensPage
            onClick={openSplitDns}
            data-testid="split-dns-row"
          />
        </Group>
        <StyledScope
          $color={details.isUnprotected ? 'nosePink' : 'value'}
          data-testid="tunnel-scope">
          {details.scopeText}
        </StyledScope>
        {details.blockedRangesText && (
          <InsetNote data-testid="blocked-ranges">{details.blockedRangesText}</InsetNote>
        )}
      </Section>
      <Section>
        <StyledActions>
          <TextAction icon="edit" disabled={!canEdit} onClick={openRanges}>
            {messages.pgettext('wireguard-tunnel-feature', 'Edit')}
          </TextAction>
          <TextAction
            icon="delete"
            disabled={!canEdit || deleteSupport === 'unsupported'}
            onClick={askToDelete}>
            {messages.pgettext('wireguard-tunnel-feature', 'Delete')}
          </TextAction>
        </StyledActions>
        {/* The last thing on the page, so that it moves nothing. */}
        <Note role="status">
          {details.conditionText ??
            (deleteSupport === 'unsupported' ? details.unsupportedText : undefined)}
        </Note>
      </Section>
      <DeleteTunnelDialog
        open={deleting}
        tunnel={askedAbout}
        details={details}
        onAskAgain={askToDelete}
        onClose={closeDialog}
      />
    </>
  );
}
