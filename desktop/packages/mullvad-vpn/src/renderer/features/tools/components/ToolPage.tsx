import React from 'react';
import styled from 'styled-components';

import { colors } from '../../../lib/foundations';
import { ActionButton, FilledField, Section } from '../../../lib/krtek';
import { Page } from '../../shell';

// Stays at the top of the page while the results scroll below it. The results come and go with
// every run, and without this the button would move when they no longer fill the page.
const StyledForm = styled(Section)({
  position: 'sticky',
  top: '4px',
  zIndex: 1,
  marginBottom: '-16px',
  paddingBottom: '16px',
  backgroundColor: colors.black,
  // Covers what scrolls through the space above the field.
  boxShadow: `0 -4px ${colors.black}`,
});

const StyledFieldLine = styled.div({
  display: 'flex',
});

const StyledButton = styled(ActionButton)({
  // Looks disabled and does nothing, but keeps the focus for whoever uses the keyboard.
  '&&[aria-disabled="true"]': {
    backgroundColor: colors.edge,
    color: colors.value,
    filter: 'none',
  },
});

export interface ToolPageProps {
  title: string;
  label: string;
  // Takes the place of the label when the text can't be used.
  invalidText: string;
  invalid: boolean;
  text: string;
  running: boolean;
  // Whether the daemon can do this at all.
  available: boolean;
  startLabel: string;
  // Without it a run can't be stopped, and the button waits for its end.
  stopLabel?: string;
  onEdit: (text: string) => void;
  onStart: () => void;
  onStop: () => void;
  children: React.ReactNode;
}

export function ToolPage({
  title,
  label,
  invalidText,
  invalid,
  text,
  running,
  available,
  startLabel,
  stopLabel,
  onEdit,
  onStart,
  onStop,
  children,
}: ToolPageProps) {
  const canStop = running && stopLabel !== undefined;
  const waiting = running && !canStop;

  const handleKeyDown = React.useCallback(
    (event: React.KeyboardEvent<HTMLInputElement>) => {
      if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
        event.preventDefault();
        onStart();
      }
    },
    [onStart],
  );
  const handleClick = React.useCallback(() => {
    if (canStop) {
      onStop();
    } else {
      onStart();
    }
  }, [canStop, onStart, onStop]);

  return (
    <Page title={title}>
      <StyledForm>
        <StyledFieldLine>
          <FilledField
            label={label}
            problemText={invalid ? invalidText : undefined}
            value={text}
            readOnly={running}
            disabled={!available}
            onValueChange={onEdit}
            onKeyDown={handleKeyDown}
            data-testid="tool-target"
          />
        </StyledFieldLine>
        <StyledButton
          $variant="main"
          disabled={!available}
          aria-disabled={waiting}
          onClick={handleClick}
          data-testid="tool-action">
          {canStop ? stopLabel : startLabel}
        </StyledButton>
      </StyledForm>
      {children}
    </Page>
  );
}
