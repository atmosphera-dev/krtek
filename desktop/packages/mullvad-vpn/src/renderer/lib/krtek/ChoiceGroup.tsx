import React from 'react';
import styled from 'styled-components';

import { colors, krtekType } from '../foundations';
import { Group } from './Group';
import { MaterialIcon } from './MaterialIcon';

const StyledChoice = styled.label({
  position: 'relative',
  display: 'flex',
  alignItems: 'center',
  gap: '10px',
  minHeight: '56px',
  padding: '6px 8px 6px 16px',
  '&:has(:disabled)': {
    opacity: 0.36,
  },
  '&:not(:has(:disabled)):hover': {
    backgroundColor: colors.menuPanel,
  },
  '&:has(:focus-visible)': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '-3px',
    borderRadius: '14px',
  },
});

// Covers the row, so it is what gets clicked. The browser does the rest, arrow keys included.
const StyledRadio = styled.input({
  position: 'absolute',
  inset: 0,
  width: '100%',
  height: '100%',
  margin: 0,
  opacity: 0,
});

// Keeps its place when the check mark is on another row.
const StyledCheckSlot = styled.span({
  flex: 'none',
  width: '24px',
  height: '24px',
});

const StyledTexts = styled.span({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  minWidth: 0,
});

const StyledTitle = styled.span<{ $selected: boolean }>(krtekType.title, (props) => ({
  color: props.$selected ? colors.hatYellow : colors.ink,
}));

const StyledHelp = styled.span(krtekType.text, {
  color: colors.value,
});

export interface Choice<T extends string> {
  value: T;
  title: string;
  help?: string;
}

export interface ChoiceGroupProps<T extends string> {
  /** For screen readers. */
  label: string;
  choices: Choice<T>[];
  // Undefined when none of them is chosen.
  value?: T;
  onChange: (value: T) => void;
  disabled?: boolean;
  'data-testid'?: string;
}

// Rows to pick one from, with a check mark on the one that is chosen.
export function ChoiceGroup<T extends string>({
  label,
  choices,
  value,
  onChange,
  disabled,
  ...props
}: ChoiceGroupProps<T>) {
  const name = React.useId();
  const handleChange = React.useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => onChange(event.target.value as T),
    [onChange],
  );

  return (
    <Group role="radiogroup" aria-label={label} {...props}>
      {choices.map((choice) => (
        <StyledChoice key={choice.value}>
          <StyledRadio
            type="radio"
            name={name}
            value={choice.value}
            checked={choice.value === value}
            disabled={disabled}
            onChange={handleChange}
          />
          <StyledCheckSlot>
            {choice.value === value && <MaterialIcon name="check" color={colors.hatYellow} />}
          </StyledCheckSlot>
          <StyledTexts>
            <StyledTitle $selected={choice.value === value}>{choice.title}</StyledTitle>
            {choice.help && <StyledHelp>{choice.help}</StyledHelp>}
          </StyledTexts>
        </StyledChoice>
      ))}
    </Group>
  );
}
