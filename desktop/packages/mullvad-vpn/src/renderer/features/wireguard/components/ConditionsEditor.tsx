import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { ConditionMode, LocalNetworkAccess } from '../../../../shared/private-networks/types';
import { colors, krtekRadius, krtekType } from '../../../lib/foundations';
import {
  ChoiceGroup,
  Group,
  Note,
  Section,
  SectionHeading,
  SettingSwitchRow,
} from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useConditionsEditor } from '../../private-networks/hooks';
import {
  addTypedRange,
  addTypedWifiName,
  removeRange,
  removeWifiName,
  typeRange,
  typeWifiName,
  withConditions,
} from '../../private-networks/utils/conditions';
import { conditionLists } from '../utils';
import { ConditionList } from './ConditionList';

const oneLine = {
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
} as const;

// Always has room for its three lines, so the fields below never move when the network changes.
const StyledLive = styled.div<{ $dimmed: boolean }>((props) => ({
  display: 'flex',
  flexDirection: 'column',
  gap: '6px',
  height: '106px',
  padding: '12px 16px',
  border: `1px solid ${colors.edge}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
  '& > *': {
    opacity: props.$dimmed ? 0.36 : 1,
  },
}));

const StyledNetwork = styled.p(krtekType.body, oneLine, {
  color: colors.ink,
});
const StyledStatus = styled.p(krtekType.text, oneLine, {
  color: colors.ink,
});

const StyledDimmable = styled.div<{ $dimmed: boolean }>((props) => ({
  opacity: props.$dimmed ? 0.36 : 1,
}));

/** 3j and 3k. `opened` are the settings when the page opened. */
export function ConditionsEditor({ opened }: { opened: LocalNetworkAccess }) {
  const editor = useConditionsEditor(opened);
  const { draft, update } = editor;
  const { enabled, mode } = draft.conditions;
  const disabled = !enabled || editor.saving;
  const lists = conditionLists(editor);

  const setEnabled = React.useCallback(
    (enabled: boolean) => update((draft) => withConditions(draft, { enabled })),
    [update],
  );
  const setMode = React.useCallback(
    (mode: ConditionMode) => update((draft) => withConditions(draft, { mode })),
    [update],
  );
  const typeWifi = React.useCallback(
    (text: string) => update((draft) => typeWifiName(draft, text)),
    [update],
  );
  const addWifi = React.useCallback(() => update(addTypedWifiName), [update]);
  const removeWifi = React.useCallback(
    (name: string) => update((draft) => removeWifiName(draft, name)),
    [update],
  );
  const typeCidr = React.useCallback(
    (text: string) => update((draft) => typeRange(draft, text)),
    [update],
  );
  const addCidr = React.useCallback(() => update(addTypedRange), [update]);
  const removeCidr = React.useCallback(
    (range: string) => update((draft) => removeRange(draft, range)),
    [update],
  );

  return (
    <EditorPage
      title={messages.pgettext('wireguard-tunnel-feature', 'Auto-switch WireGuard')}
      dirty={editor.dirty}
      saving={editor.saving}
      errorText={editor.errorText}
      saveText={messages.gettext('Save')}
      canSave={editor.canSave && editor.dirty}
      onSave={editor.save}>
      <Group>
        <SettingSwitchRow
          title={messages.pgettext('wireguard-tunnel-feature', 'Enable conditional switching')}
          checked={enabled}
          disabled={editor.saving}
          onChange={setEnabled}
          data-testid="conditions-enabled"
        />
      </Group>
      <ChoiceGroup<ConditionMode>
        label={messages.pgettext('wireguard-tunnel-feature', 'Auto-switch WireGuard')}
        choices={[
          {
            value: 'pause-on-match',
            title: messages.pgettext('wireguard-tunnel-feature', 'Pause on matching networks'),
            help: messages.pgettext(
              'wireguard-tunnel-feature',
              'Pause WireGuard here and connect everywhere else.',
            ),
          },
          {
            value: 'connect-only-on-match',
            title: messages.pgettext(
              'wireguard-tunnel-feature',
              'Connect only on matching networks',
            ),
            help: messages.pgettext(
              'wireguard-tunnel-feature',
              'Run WireGuard only on a matching Wi-Fi or IP range.',
            ),
          },
        ]}
        value={mode}
        onChange={setMode}
        disabled={disabled}
      />
      <Section>
        <StyledDimmable $dimmed={!enabled}>
          <SectionHeading>
            {messages.pgettext('wireguard-tunnel-feature', 'Matching conditions')}
          </SectionHeading>
        </StyledDimmable>
        <StyledDimmable $dimmed={!enabled}>
          <Note>{messages.pgettext('wireguard-tunnel-feature', 'Any one match is enough.')}</Note>
        </StyledDimmable>
        <StyledLive $dimmed={!enabled} data-testid="live-match">
          <StyledNetwork>{editor.networkText}</StyledNetwork>
          <div role="status">
            <StyledStatus>{editor.liveText}</StyledStatus>
            {/* About the conditions, which do nothing while they are off. */}
            <StyledStatus>{enabled && editor.futureText}</StyledStatus>
          </div>
        </StyledLive>
      </Section>
      <ConditionList
        {...lists.wifi}
        disabled={disabled}
        dimmed={!enabled}
        onType={typeWifi}
        onAdd={addWifi}
        onAddCurrent={editor.addCurrentWifi}
        onRemove={removeWifi}
        data-testid="wifi-conditions"
      />
      <ConditionList
        {...lists.ranges}
        disabled={disabled}
        dimmed={!enabled}
        onType={typeCidr}
        onAdd={addCidr}
        onAddCurrent={editor.addCurrentSubnet}
        onRemove={removeCidr}
        data-testid="range-conditions"
      />
    </EditorPage>
  );
}
