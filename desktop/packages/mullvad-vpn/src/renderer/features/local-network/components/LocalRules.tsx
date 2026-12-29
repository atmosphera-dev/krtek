import React from 'react';
import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { LocalRule } from '../../../../shared/private-networks/types';
import { RoutePath } from '../../../../shared/routes';
import { colors, krtekType } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import {
  ActionButton,
  ConfirmDialog,
  Group,
  Note,
  PlainHeading,
  Section,
  SettingSwitchRow,
  TextAction,
} from '../../../lib/krtek';
import { generateRoutePath } from '../../../lib/routeHelpers';
import { useLocalRules } from '../../private-networks/hooks';
import { canChangePolicy } from '../../private-networks/utils/policy';
import { ruleName } from '../../private-networks/utils/texts';

// Four lines, which is what the longest of these texts takes in the smallest window. The rules below
// stay in place when it changes.
const StyledStatus = styled.div({
  minHeight: '80px',
});

// Two lines, for the same reason. Not there at all with a daemon that never has something to say.
const StyledGuard = styled.div({
  minHeight: '40px',
});

const StyledRules = styled.ul({
  listStyle: 'none',
});

type LocalRules = ReturnType<typeof useLocalRules>;

export function LocalRules() {
  const history = useHistory();
  const rules = useLocalRules();
  const { condition, saving, setEnabled, setSkipForExcludedApps, clearError } = rules;
  const { errorText, conditionText, forwardingText, guardText, isUnprotected } = rules;
  const [askingToEnable, setAskingToEnable] = React.useState(false);
  const addButtonRef = React.useRef<HTMLButtonElement>(null);
  // The button that had the focus is gone with its rule.
  const focusAddButton = React.useCallback(
    () => addButtonRef.current?.focus({ preventScroll: true }),
    [],
  );
  const deletion = useRuleDeletion(rules, focusAddButton);

  const canChange = canChangePolicy(condition);
  // The question about deleting shows its own errors.
  const problem = conditionText ?? (deletion.open ? undefined : errorText);

  const changeEnabled = React.useCallback(
    (enabled: boolean) => {
      if (enabled) {
        clearError();
        setAskingToEnable(true);
      } else {
        void setEnabled(false);
      }
    },
    [setEnabled, clearError],
  );
  const cancelEnable = React.useCallback(() => setAskingToEnable(false), []);
  const enable = React.useCallback(() => {
    setAskingToEnable(false);
    void setEnabled(true);
  }, [setEnabled]);
  const addRule = React.useCallback(
    () => history.push(generateRoutePath(RoutePath.localNetworkRule, {})),
    [history],
  );

  return (
    <>
      <Section>
        <PlainHeading>
          {messages.pgettext('local-network-rules-feature', 'Local network rules')}
        </PlainHeading>
        <Note $color="ink">
          {messages.pgettext(
            'local-network-rules-feature',
            'Save local addresses, optionally for a specific Wi-Fi.',
          )}
        </Note>
        <Group>
          <SettingSwitchRow
            title={messages.pgettext('local-network-rules-feature', 'Local network rules')}
            checked={rules.enabled}
            disabled={!canChange}
            onChange={changeEnabled}
            data-testid="local-rules-switch"
          />
        </Group>
        <Group>
          <SettingSwitchRow
            title={messages.pgettext(
              'local-network-rules-feature',
              'Excluded apps skip local rules',
            )}
            checked={rules.skipForExcludedApps}
            disabled={!canChange}
            onChange={setSkipForExcludedApps}
            data-testid="excluded-apps-switch"
          />
        </Group>
        <Note $color="ink">
          {messages.pgettext(
            'local-network-rules-feature',
            'On: Excluded apps skip local rules and the WireGuard tunnel. Off: They can use both while Mullvad is disconnected. Changing this setting or the Mullvad connection can close open connections.',
          )}
        </Note>
        <StyledStatus role="status" data-testid="local-rules-status">
          <Note $color={problem || isUnprotected ? 'nosePink' : 'ink'}>
            {problem ?? forwardingText}
          </Note>
        </StyledStatus>
        {guardText !== undefined && (
          <StyledGuard role="status" data-testid="local-guard">
            <Note $color="ink">{guardText}</Note>
          </StyledGuard>
        )}
      </Section>
      {rules.rules.length > 0 ? (
        <StyledRules>
          {rules.rules.map((item, index) => (
            // A damaged file can have an ID twice.
            <RuleItem
              key={`${item.rule.id}-${index}`}
              {...item}
              canChange={canChange}
              onDelete={deletion.ask}
            />
          ))}
        </StyledRules>
      ) : (
        canChange && (
          <Note $color="ink">
            {messages.pgettext(
              'local-network-rules-feature',
              'Add a rule to choose local addresses.',
            )}
          </Note>
        )
      )}
      <ActionButton ref={addButtonRef} $variant="secondary" disabled={!canChange} onClick={addRule}>
        {messages.pgettext('local-network-rules-feature', 'Add rule')}
      </ActionButton>
      <ConfirmDialog
        open={askingToEnable}
        title={messages.pgettext('local-network-rules-feature', 'Enable local network rules?')}
        text={rules.enableText}
        cancelText={messages.gettext('Cancel')}
        confirmText={messages.gettext('Enable')}
        onCancel={cancelEnable}
        onConfirm={enable}
      />
      <ConfirmDialog
        open={deletion.open}
        title={messages.pgettext('local-network-rules-feature', 'Delete rule?')}
        text={deletion.rule && deleteRuleText(deletion.rule)}
        errorText={saving ? undefined : errorText}
        cancelText={messages.gettext('Cancel')}
        confirmText={messages.pgettext('local-network-rules-feature', 'Delete')}
        destructive
        onCancel={deletion.cancel}
        onConfirm={deletion.confirm}
      />
    </>
  );
}

function deleteRuleText(rule: LocalRule): string {
  return sprintf(
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(name)s - the name of a rule
    messages.pgettext('local-network-rules-feature', 'Delete “%(name)s”?'),
    { name: ruleName(rule) },
  );
}

/** Asks about the rule as it was shown, and keeps asking while it could not be deleted. */
function useRuleDeletion({ deleteRule, clearError }: LocalRules, onDeleted: () => void) {
  const [open, setOpen] = React.useState(false);
  // Stays when the question closes, so that its text doesn't change while it fades away.
  const [rule, setRule] = React.useState<LocalRule>();
  // As it was when the user was asked. After a try whose answer was lost, only the other one is left.
  const [hadTwin, setHadTwin] = React.useState(false);
  const deleted = React.useRef(false);
  // Deleting can still be going on when the user cancels and asks about another rule.
  const question = React.useRef(0);

  const ask = React.useCallback(
    (rule: LocalRule, hasTwin: boolean) => {
      question.current++;
      clearError();
      setRule(rule);
      setHadTwin(hasTwin);
      setOpen(true);
    },
    [clearError],
  );
  const cancel = React.useCallback(() => {
    question.current++;
    clearError();
    setOpen(false);
  }, [clearError]);
  const confirm = React.useCallback(async () => {
    const answered = question.current;
    if (rule && (await deleteRule(rule, hadTwin)) && answered === question.current) {
      deleted.current = true;
      setOpen(false);
    }
  }, [rule, hadTwin, deleteRule]);

  // Nothing behind the question can have the focus before it has closed.
  React.useEffect(() => {
    if (!open && deleted.current) {
      deleted.current = false;
      onDeleted();
    }
  }, [open, onDeleted]);

  return { open, rule, ask, cancel, confirm };
}

const StyledRule = styled.li({
  display: 'flex',
  flexDirection: 'column',
  gap: '4px',
  padding: '12px 0 4px',
  borderTop: `1px solid ${colors.edge}`,
});

const StyledRuleName = styled.h3(krtekType.title, {
  color: colors.ink,
  overflowWrap: 'anywhere',
});

// Changes with the network, so it always takes one line.
const StyledRuleState = styled(Note)({
  height: '20px',
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
});

const StyledRuleActions = styled.div({
  display: 'flex',
  gap: '16px',
  '& > *': {
    paddingLeft: 0,
  },
});

type RuleItemProps = LocalRules['rules'][number] & {
  canChange: boolean;
  onDelete: (rule: LocalRule, hasTwin: boolean) => void;
};

function RuleItem({
  rule,
  name,
  rangesText,
  networkText,
  stateText,
  canChange,
  canEdit,
  hasTwin,
  onDelete,
}: RuleItemProps) {
  const history = useHistory();
  const nameId = React.useId();
  const editRule = React.useCallback(
    () => history.push(generateRoutePath(RoutePath.localNetworkRule, { id: rule.id })),
    [history, rule.id],
  );
  const deleteRule = React.useCallback(() => onDelete(rule, hasTwin), [onDelete, rule, hasTwin]);

  return (
    <StyledRule data-testid="local-rule">
      <StyledRuleName id={nameId}>{name}</StyledRuleName>
      <Note $color="ink">{rangesText}</Note>
      <Note $color="ink">{networkText}</Note>
      <StyledRuleState $color="ink" data-testid="local-rule-state">
        {stateText}
      </StyledRuleState>
      <StyledRuleActions>
        <TextAction disabled={!canChange || !canEdit} aria-describedby={nameId} onClick={editRule}>
          {messages.pgettext('local-network-rules-feature', 'Edit')}
        </TextAction>
        <TextAction disabled={!canChange} aria-describedby={nameId} onClick={deleteRule}>
          {messages.pgettext('local-network-rules-feature', 'Delete')}
        </TextAction>
      </StyledRuleActions>
    </StyledRule>
  );
}
