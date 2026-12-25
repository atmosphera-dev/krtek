import React from 'react';
import styled from 'styled-components';

import { colors, krtekType } from '../../../lib/foundations';

// The label and the text share one cell. The label is in the place of the text until there is one.
const StyledField = styled.div({
  display: 'grid',
  flex: 'none',
  minHeight: '56px',
  overflow: 'hidden',
  borderBottom: `1px solid ${colors.value}`,
  borderRadius: '4px 4px 0 0',
  backgroundColor: colors.panel,
  '& > *': {
    gridArea: '1 / 1',
  },
  '&:focus-within': {
    borderBottomColor: colors.hatYellow,
    boxShadow: `inset 0 -1px ${colors.hatYellow}`,
  },
  '&:has(:disabled)': {
    opacity: 0.36,
  },
});

const StyledLabel = styled.label(krtekType.body, {
  alignSelf: 'start',
  padding: '17px 16px 0',
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
  color: colors.ink,
  pointerEvents: 'none',
  ':focus + &, :not(:placeholder-shown) + &': {
    paddingTop: '8px',
    fontSize: '12px',
    lineHeight: '16px',
  },
});

const textStyles = {
  width: '100%',
  minWidth: 0,
  border: 'none',
  outline: 'none',
  padding: '24px 16px 9px',
  backgroundColor: 'transparent',
  color: colors.ink,
  caretColor: colors.hatYellow,
} as const;

const StyledInput = styled.input(krtekType.body, textStyles);

// As high as its text, so that only the page scrolls.
const StyledTextArea = styled.textarea(krtekType.body, textStyles, {
  minHeight: '230px',
  resize: 'none',
  overflowWrap: 'anywhere',
  fieldSizing: 'content',
});

const plainText = {
  autoComplete: 'off',
  autoCorrect: 'off',
  autoCapitalize: 'off',
  spellCheck: false,
  // Only tells the label that there is no text yet.
  placeholder: ' ',
} as const;

interface ConfigFieldProps {
  name: string;
  label: string;
  /** Masked while typing. */
  secret?: boolean;
  autoFocus?: boolean;
  disabled?: boolean;
}

/**
 * A field of a configuration that can hold a key. It has no `value` on purpose: React copies that
 * into its own memory and into an attribute of the page. The text is only in the field itself, where
 * `useClearedOnLeave` removes it.
 */
export function ConfigField({ label, secret = false, ...props }: ConfigFieldProps) {
  const id = React.useId();

  return (
    <StyledField>
      <StyledInput {...plainText} {...props} type={secret ? 'password' : 'text'} id={id} />
      <StyledLabel htmlFor={id}>{label}</StyledLabel>
    </StyledField>
  );
}

/** The same for a whole configuration. */
export function ConfigTextArea({ label, ...props }: Omit<ConfigFieldProps, 'secret'>) {
  const id = React.useId();

  return (
    <StyledField>
      <StyledTextArea {...plainText} {...props} id={id} />
      <StyledLabel htmlFor={id}>{label}</StyledLabel>
    </StyledField>
  );
}
