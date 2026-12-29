import React from 'react';
import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { LocalRule } from '../../../../shared/private-networks/types';
import {
  FilledField,
  Group,
  Note,
  PlainHeading,
  RepeatedFields,
  Section,
  SettingSwitchRow,
  TextAction,
} from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useLocalNetworkAccess, useRuleEditor } from '../../private-networks/hooks';
import { canChangePolicy } from '../../private-networks/utils/policy';
import { createRow, removeRow, Row, splitRanges } from '../../private-networks/utils/rows';
import { RuleDraft, typeRuleWifiName, WifiRow } from '../../private-networks/utils/rule-draft';
import { problemText } from '../../private-networks/utils/texts';

// The answer about the connected Wi-Fi can come later, so its place is always there. The longest one
// takes two lines in a narrow window.
const StyledWifiText = styled.div({
  minHeight: '20px',
  '@media (max-width: 719.98px)': {
    minHeight: '40px',
  },
});

interface RuleEditorPageProps {
  /** Missing for a new rule. */
  original?: LocalRule;
  /** There is something to lose before anything is changed here. */
  dirty?: boolean;
  /** Takes the rule instead of saving it, to save it together with split DNS. */
  onStage?: (rule: LocalRule) => void;
  onClose?: () => void;
}

export function RuleEditorPage({ original, dirty = false, onStage, onClose }: RuleEditorPageProps) {
  const { condition, conditionText } = useLocalNetworkAccess();
  const editor = useRuleEditor(original);
  const { draft, rule, update } = editor;
  const [stageProblem, setStageProblem] = React.useState(false);

  const change = React.useCallback(
    (change: (draft: RuleDraft) => RuleDraft) => {
      setStageProblem(false);
      update(change);
    },
    [update],
  );
  const setName = React.useCallback(
    (name: string) => change((draft) => ({ ...draft, name })),
    [change],
  );
  const setRanges = React.useCallback(
    (ranges: Row[]) => change((draft) => ({ ...draft, ranges })),
    [change],
  );
  const setEnabled = React.useCallback(
    (enabled: boolean) => change((draft) => ({ ...draft, enabled })),
    [change],
  );
  const addWifiName = React.useCallback(
    () => change((draft) => ({ ...draft, wifiNames: [...draft.wifiNames, createRow()] })),
    [change],
  );

  const { fillConnectedWifi, wifiText } = editor;
  const wifiTextRef = React.useRef<HTMLDivElement>(null);
  const isAsking = React.useRef(false);
  const askForWifi = React.useCallback(() => {
    isAsking.current = true;
    setStageProblem(false);
    fillConnectedWifi();
  }, [fillConnectedWifi]);
  // The click can add a field that moves the answer out of sight. An answer that comes later stays
  // where it is.
  React.useEffect(() => {
    if (isAsking.current) {
      isAsking.current = false;
      wifiTextRef.current?.scrollIntoView({ block: 'nearest' });
    }
  });

  const stage = React.useCallback(() => {
    setStageProblem(rule === undefined);
    return Promise.resolve(rule !== undefined);
  }, [rule]);
  const onStaged = React.useCallback(() => rule && onStage?.(rule), [rule, onStage]);

  const canSave = onStage ? condition === 'split-dns-invalid' : canChangePolicy(condition);
  const errorText = stageProblem ? problemText('invalid-rule') : editor.errorText;

  return (
    <EditorPage
      title={
        original
          ? messages.pgettext('local-network-rules-feature', 'Edit rule')
          : messages.pgettext('local-network-rules-feature', 'Add rule')
      }
      dirty={dirty || editor.dirty}
      saving={editor.saving}
      errorText={
        canSave ? withSuggestion(errorText, editor.suggestedRange) : (errorText ?? conditionText)
      }
      saveText={
        onStage
          ? messages.gettext('Next')
          : messages.pgettext('local-network-rules-feature', 'Save rule')
      }
      canSave={canSave}
      onSave={onStage ? stage : editor.save}
      onSaved={onStage ? onStaged : undefined}
      onClose={onClose}>
      <Section>
        <FilledField
          label={messages.pgettext('local-network-rules-feature', 'Name')}
          value={draft.name}
          onValueChange={setName}
          data-testid="rule-name"
        />
        <RepeatedFields
          rows={draft.ranges}
          onChange={setRanges}
          label={messages.pgettext('local-network-rules-feature', 'Local range')}
          placeholder="192.168.1.0/24"
          addText={messages.pgettext('wireguard-tunnel-feature', 'Add range')}
          removeText={removeRangeText}
          problemText={editor.rangeProblemText}
          split={splitRanges}
          data-testid="rule-range"
        />
        <Note $color="ink">
          {messages.pgettext(
            'local-network-rules-feature',
            'Use local ranges such as 192.168.1.0/24. Separate ranges with commas.',
          )}
        </Note>
      </Section>
      <Section>
        <PlainHeading>
          {messages.pgettext('local-network-rules-feature', 'Wi-Fi names (optional)')}
        </PlainHeading>
        {draft.wifiNames.map((row) => (
          <WifiNameField key={row.id} row={row} onUpdate={change} />
        ))}
        <TextAction disabled={!editor.canAddWifiName} onClick={addWifiName}>
          {messages.pgettext('local-network-rules-feature', 'Add Wi-Fi name')}
        </TextAction>
        <Note $color="ink">
          {messages.pgettext(
            'local-network-rules-feature',
            'Match names exactly, including spaces. Leave empty for any network.',
          )}
        </Note>
        <TextAction onClick={askForWifi}>
          {messages.pgettext('local-network-rules-feature', 'Use connected Wi-Fi')}
        </TextAction>
        <StyledWifiText ref={wifiTextRef} role="status" data-testid="wifi-text">
          <Note $color="ink">{wifiText}</Note>
        </StyledWifiText>
      </Section>
      <Group>
        <SettingSwitchRow
          title={messages.pgettext('local-network-rules-feature', 'Enable rule')}
          checked={draft.enabled}
          onChange={setEnabled}
          data-testid="rule-enabled"
        />
      </Group>
    </EditorPage>
  );
}

interface WifiNameFieldProps {
  row: WifiRow;
  onUpdate: (change: (draft: RuleDraft) => RuleDraft) => void;
}

function WifiNameField({ row: { id, text }, onUpdate }: WifiNameFieldProps) {
  const setText = React.useCallback(
    (text: string) => onUpdate((draft) => typeRuleWifiName(draft, id, text)),
    [onUpdate, id],
  );
  const remove = React.useCallback(
    () => onUpdate((draft) => ({ ...draft, wifiNames: removeRow(draft.wifiNames, id) })),
    [onUpdate, id],
  );

  return (
    <>
      <FilledField
        label={messages.pgettext('local-network-rules-feature', 'Wi-Fi name')}
        value={text}
        onValueChange={setText}
        data-testid="rule-wifi-name"
      />
      <TextAction onClick={remove}>
        {messages.pgettext('local-network-rules-feature', 'Remove Wi-Fi name')}
      </TextAction>
    </>
  );
}

function withSuggestion(errorText?: string, suggestedRange?: string): string | undefined {
  const suggestion =
    suggestedRange &&
    sprintf(
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(range)s - a network, such as "192.168.1.0/24"
      messages.pgettext('local-network-rules-feature', 'Use %(range)s instead.'),
      { range: suggestedRange },
    );
  return errorText && suggestion ? `${errorText} ${suggestion}` : errorText;
}

function removeRangeText(position: number): string {
  return sprintf(
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(position)d - which of the ranges in the list, counted from 1
    messages.pgettext('wireguard-tunnel-feature', 'Remove range %(position)d'),
    { position },
  );
}
