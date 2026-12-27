import React, { useCallback, useContext, useMemo, useState } from 'react';
import styled from 'styled-components';

import { colors } from '../../lib/foundations';
import { AriaInputGroup, AriaLabel } from '../AriaGroup';
import { buttonText, measurements } from '../common-styles';
import { useSettingsFormErrorReporter } from './SettingsForm';
import { StyledSettingsGroup } from './SettingsGroup';

const StyledSettingsRow = styled.label<{ $invalid: boolean }>((props) => ({
  display: 'flex',
  alignItems: 'center',

  marginBottom: measurements.rowVerticalMargin,
  padding: '0 16px',
  minHeight: '56px',
  backgroundColor: colors.panel,
  borderRadius: '16px',

  [`${StyledSettingsGroup} &&`]: {
    marginBottom: 0,
  },

  [`${StyledSettingsGroup} &&:not(:last-child)`]: {
    marginBottom: '-1px',
    borderBottomLeftRadius: 0,
    borderBottomRightRadius: 0,
  },

  [`${StyledSettingsGroup} &&:not(:first-child)`]: {
    borderTopLeftRadius: 0,
    borderTopRightRadius: 0,
  },

  position: 'relative',
  border: `1px solid ${props.$invalid ? colors.red : colors.edge}`,
  outline: `1px solid ${props.$invalid ? colors.red : colors.transparent}`,
  // Above the rows next to it, which share their line with it.
  zIndex: props.$invalid ? 1 : 0,
  '&&:focus-within': {
    zIndex: 2,
    borderColor: props.$invalid ? colors.red : colors.hatYellow,
    outlineColor: props.$invalid ? colors.red : colors.hatYellow,
  },
}));

const StyledLabel = styled.div(buttonText, {
  display: 'flex',
  flex: 1,
  margin: '4px 0',
});

const StyledInputContainer = styled.div({
  display: 'flex',
  flex: 1,
  justifyContent: 'end',
});

interface SettingsRowContext {
  invalid: boolean;
  setInvalid: (invalid: boolean) => void;
}

// Keeps track of input validity to show red border if an invalid value is provided.
const settingsRowContext = React.createContext<SettingsRowContext>({
  invalid: false,
  setInvalid: (_invalid: boolean) => {
    throw new Error('setInvalid not defined');
  },
});

export function useSettingsRowContext() {
  return useContext(settingsRowContext);
}

export interface IndentedRowProps {
  label: string;
  infoMessage?: string | Array<string>;
  errorMessage?: string;
}

export function SettingsRow(props: React.PropsWithChildren<IndentedRowProps>) {
  const { reportError, unsetError } = useSettingsFormErrorReporter();
  const [invalid, setInvalid] = useState(false);

  const setInvalidImpl = useCallback(
    (invalid: boolean) => {
      setInvalid(invalid);
      if (props.errorMessage !== undefined && invalid) {
        reportError(props.errorMessage);
      } else if (!invalid) {
        unsetError();
      }
    },
    [props.errorMessage, reportError, unsetError],
  );

  const contextValue = useMemo(
    () => ({ invalid, setInvalid: setInvalidImpl }),
    [invalid, setInvalidImpl],
  );

  return (
    <settingsRowContext.Provider value={contextValue}>
      <AriaInputGroup>
        <AriaLabel>
          <StyledSettingsRow $invalid={invalid}>
            <StyledLabel>{props.label}</StyledLabel>
            <StyledInputContainer>{props.children}</StyledInputContainer>
          </StyledSettingsRow>
        </AriaLabel>
      </AriaInputGroup>
    </settingsRowContext.Provider>
  );
}
