import React from 'react';
import styled from 'styled-components';

import { colors, krtekType } from '../foundations';
import { RowButton } from './Row';
import { SwitchTrack } from './SwitchRow';

// As high as its text. Use `SwitchRow` for a text that changes with the state of a connection.
const StyledRow = styled(RowButton)({
  height: 'auto',
  minHeight: '56px',
  padding: '6px 8px 6px 16px',
});

const StyledTexts = styled.span<{ $dimmed: boolean }>((props) => ({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  minWidth: 0,
  opacity: props.$dimmed ? 0.36 : 1,
}));

const StyledTitle = styled.span(krtekType.title);

const StyledHelp = styled.span(krtekType.text, {
  color: colors.value,
});

export interface SettingSwitchRowProps {
  title: string;
  help?: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  'data-testid'?: string;
}

export function SettingSwitchRow({
  title,
  help,
  checked,
  disabled = false,
  onChange,
  'data-testid': testId,
}: SettingSwitchRowProps) {
  const helpId = React.useId();
  const toggle = React.useCallback(() => onChange(!checked), [onChange, checked]);

  return (
    <StyledRow
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={title}
      aria-describedby={help && helpId}
      disabled={disabled}
      onClick={toggle}
      data-testid={testId}>
      <StyledTexts $dimmed={disabled}>
        <StyledTitle>{title}</StyledTitle>
        {help && <StyledHelp id={helpId}>{help}</StyledHelp>}
      </StyledTexts>
      <SwitchTrack checked={checked} disabled={disabled} />
    </StyledRow>
  );
}
