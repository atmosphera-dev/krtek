import React from 'react';
import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { colors, krtekType } from '../../../lib/foundations';
import {
  FilledField,
  Group,
  MaterialIcon,
  Note,
  Section,
  SectionHeading,
  TextAction,
} from '../../../lib/krtek';
import { ConditionEntry, ConditionListTexts } from '../utils';

const oneLine = {
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
} as const;

const StyledDimmable = styled.div<{ $dimmed: boolean }>((props) => ({
  opacity: props.$dimmed ? 0.36 : 1,
}));

const StyledEntry = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '10px',
  height: '56px',
  padding: '0 16px',
});

const StyledEntryText = styled.span<{ $dimmed: boolean }>(krtekType.body, oneLine, (props) => ({
  flex: 1,
  minWidth: 0,
  color: colors.ink,
  opacity: props.$dimmed ? 0.36 : 1,
}));

const StyledRemove = styled.button({
  flex: 'none',
  borderRadius: '50%',
  color: colors.ink,
  '&:not(:disabled):hover': {
    color: colors.hatYellow,
  },
  '&:disabled': {
    opacity: 0.36,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '2px',
  },
});

const StyledForm = styled.form({
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  '& > :first-child': {
    flex: 1,
  },
  '& > button': {
    alignSelf: 'center',
  },
});

// The name of the network changes with the network, and must not change the height of the page.
const StyledAddCurrent = styled(TextAction)({
  display: 'flex',
  maxWidth: '100%',
});

const StyledAddCurrentText = styled.span(oneLine, {
  minWidth: 0,
});

interface ConditionListProps extends ConditionListTexts {
  disabled: boolean;
  dimmed: boolean;
  onType: (text: string) => void;
  onAdd: () => void;
  onAddCurrent: () => void;
  onRemove: (id: string) => void;
  'data-testid'?: string;
}

/** The Wi-Fi names or the IP ranges, with a field to add another one. */
export function ConditionList({
  heading,
  entries,
  fieldLabel,
  typed,
  problemText,
  addCurrentText,
  canAddCurrent,
  disabled,
  dimmed,
  onType,
  onAdd,
  onAddCurrent,
  onRemove,
  'data-testid': testId,
}: ConditionListProps) {
  const fieldRef = React.useRef<HTMLInputElement>(null);

  const add = React.useCallback(
    (event: React.FormEvent) => {
      event.preventDefault();
      onAdd();
      fieldRef.current?.focus();
    },
    [onAdd],
  );
  // The button goes away with its row, so keyboard users go on with the field.
  const remove = React.useCallback(
    (id: string) => {
      onRemove(id);
      fieldRef.current?.focus();
    },
    [onRemove],
  );

  return (
    <Section data-testid={testId}>
      <StyledDimmable $dimmed={dimmed}>
        <SectionHeading>{heading}</SectionHeading>
      </StyledDimmable>
      {entries.length > 0 && (
        <Group>
          {entries.map((entry) => (
            <Entry
              key={entry.id}
              entry={entry}
              disabled={disabled}
              dimmed={dimmed}
              onRemove={remove}
            />
          ))}
        </Group>
      )}
      <StyledForm onSubmit={add}>
        <FilledField
          ref={fieldRef}
          label={fieldLabel}
          value={typed}
          // What was typed before switching off has to be cleared before saving.
          disabled={disabled && typed === ''}
          onValueChange={onType}
        />
        <TextAction type="submit" disabled={disabled}>
          {messages.pgettext('wireguard-tunnel-feature', 'Add')}
        </TextAction>
      </StyledForm>
      {problemText && (
        <Note $color="nosePink" role="alert">
          {problemText}
        </Note>
      )}
      <StyledAddCurrent disabled={disabled || !canAddCurrent} onClick={onAddCurrent}>
        <StyledAddCurrentText>{addCurrentText}</StyledAddCurrentText>
      </StyledAddCurrent>
    </Section>
  );
}

interface EntryProps {
  entry: ConditionEntry;
  disabled: boolean;
  dimmed: boolean;
  onRemove: (id: string) => void;
}

function Entry({ entry: { id, text }, disabled, dimmed, onRemove }: EntryProps) {
  const remove = React.useCallback(() => onRemove(id), [onRemove, id]);

  return (
    <StyledEntry>
      <StyledEntryText $dimmed={dimmed}>{text}</StyledEntryText>
      <StyledRemove
        type="button"
        aria-label={sprintf(
          // TRANSLATORS: For screen readers. Available placeholders:
          // TRANSLATORS: %(name)s - the Wi-Fi name or IP range that gets removed
          messages.pgettext('wireguard-tunnel-feature', 'Remove %(name)s'),
          { name: text },
        )}
        disabled={disabled}
        onClick={remove}>
        <MaterialIcon name="close" />
      </StyledRemove>
    </StyledEntry>
  );
}
