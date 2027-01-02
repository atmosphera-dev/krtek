import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { colors, krtekType } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import { ActionButton, Group, Note, SettingSwitchRow } from '../../../lib/krtek';
import { generateRoutePath } from '../../../lib/routeHelpers';
import { useSplitDns } from '../../private-networks/hooks';

const StyledValues = styled.div({
  display: 'flex',
  flexDirection: 'column',
  justifyContent: 'center',
  gap: '2px',
  minHeight: '56px',
  padding: '8px 16px',
});

const StyledLabel = styled.h2(krtekType.text, {
  color: colors.value,
});

const StyledValue = styled.p(krtekType.body, {
  color: colors.ink,
  overflowWrap: 'anywhere',
  userSelect: 'text',
  cursor: 'text',
});

// Says where split DNS is used, what keeps it from being used, or why it could not be changed. The
// longest of these takes two lines, and the button below stays in place.
const StyledStatus = styled.div({
  minHeight: '40px',
});

export function SplitDnsSummary({ splitDns }: { splitDns: ReturnType<typeof useSplitDns> }) {
  const history = useHistory();
  const { domains, resolver, pathText, ruleText, needsRepair, errorText, setEnabled } = splitDns;
  const { stateText, usedOnText, needsAttention } = splitDns;

  const changeEnabled = React.useCallback(
    async (enabled: boolean) => {
      if ((await setEnabled(enabled)) === 'needs-editor') {
        history.push(generateRoutePath(RoutePath.splitDnsEditor, { turnOn: 'on' }));
      }
    },
    [history, setEnabled],
  );
  const edit = React.useCallback(
    () => history.push(generateRoutePath(RoutePath.splitDnsEditor, {})),
    [history],
  );

  return (
    <>
      {needsRepair && (
        <Note $color="nosePink">
          {messages.pgettext(
            'split-dns-feature',
            'The saved split DNS settings are invalid. Edit them to fix this.',
          )}
        </Note>
      )}
      <Group>
        <SettingSwitchRow
          title={messages.pgettext('split-dns-feature', 'Use Split DNS')}
          checked={splitDns.enabled}
          disabled={needsRepair}
          onChange={changeEnabled}
          data-testid="split-dns-switch"
        />
      </Group>
      <Group data-testid="split-dns-summary">
        {domains.length > 0 && (
          <Values label={messages.pgettext('split-dns-feature', 'Domains')} values={domains} />
        )}
        {resolver && (
          <Values
            label={messages.pgettext('split-dns-feature', 'DNS server IP')}
            values={[resolver]}
          />
        )}
        {pathText && (
          <Values
            label={messages.pgettext('split-dns-feature', 'Connection')}
            values={[pathText]}
          />
        )}
        {ruleText && (
          <Values
            label={messages.pgettext('split-dns-feature', 'Local network')}
            values={[ruleText]}
          />
        )}
      </Group>
      <StyledStatus role="status" data-testid="split-dns-status">
        <Note $color={errorText || needsAttention ? 'nosePink' : 'value'}>
          {errorText ?? stateText ?? usedOnText}
        </Note>
      </StyledStatus>
      <ActionButton $variant="secondary" onClick={edit}>
        {messages.pgettext('split-dns-feature', 'Edit Split DNS')}
      </ActionButton>
      <Note>
        {messages.pgettext(
          'split-dns-feature',
          'If the server can’t be reached, Krtek won’t ask another DNS server.',
        )}
      </Note>
      <Note>
        {messages.pgettext(
          'split-dns-feature',
          'DNS answers do not add local network rules. Use full names, like nas.lan; bare names are not expanded.',
        )}
      </Note>
      <Note>
        {
          // New wording: desktop has no Private DNS setting.
          messages.pgettext(
            'split-dns-feature',
            'Apps with their own secure DNS (for example Chrome) skip split DNS. Turn it off to use it.',
          )
        }
      </Note>
    </>
  );
}

function Values({ label, values }: { label: string; values: string[] }) {
  return (
    <StyledValues>
      <StyledLabel>{label}</StyledLabel>
      {values.map((value) => (
        <StyledValue key={value}>{value}</StyledValue>
      ))}
    </StyledValues>
  );
}
