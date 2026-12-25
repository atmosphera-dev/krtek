import React, { useCallback, useContext, useMemo, useState } from 'react';
import styled from 'styled-components';

import { Icon } from '../../lib/components';
import { colors } from '../../lib/foundations';
import { AriaInputGroup, AriaLabel } from '../AriaGroup';
import { buttonText, measurements, tinyText } from '../common-styles';
import { StyledSettingsGroup, useSettingsGroupContext } from './SettingsGroup';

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

const StyledSettingsRowErrorMessage = styled.div(tinyText, {
  display: 'flex',
  alignItems: 'center',
  marginLeft: '16px',
  marginRight: '16px',
  marginTop: '4px',
  color: colors.whiteAlpha60,
});

const StyledErrorMessageAlertIcon = styled(Icon)({
  marginRight: '5px',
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
  const { reportError, unsetError } = useSettingsGroupContext();
  const [invalid, setInvalid] = useState(false);

  const setInvalidImpl = useCallback(
    (invalid: boolean) => {
      setInvalid(invalid);
      if (reportError !== undefined && props.errorMessage !== undefined && invalid) {
        reportError(props.errorMessage);
      } else if (unsetError !== undefined && !invalid) {
        unsetError?.();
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
        {reportError === undefined && invalid && props.errorMessage && (
          <SettingsRowErrorMessage>{props.errorMessage}</SettingsRowErrorMessage>
        )}
      </AriaInputGroup>
    </settingsRowContext.Provider>
  );
}

export function SettingsRowErrorMessage(props: React.PropsWithChildren) {
  return (
    <StyledSettingsRowErrorMessage>
      <StyledErrorMessageAlertIcon icon="alert-circle" color="red" size="small" />
      {props.children}
    </StyledSettingsRowErrorMessage>
  );
}
