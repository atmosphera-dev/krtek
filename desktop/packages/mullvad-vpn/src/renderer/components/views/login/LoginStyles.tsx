import styled from 'styled-components';

import { colors, krtekRadius, krtekType } from '../../../lib/foundations';
import FormattableTextInput from '../../FormattableTextInput';

export const StyledForm = styled.form({
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
});

export const StyledFields = styled.div({
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
});

export const StyledInputLabel = styled.label(krtekType.text, {
  paddingLeft: '4px',
  color: colors.value,
});

export const StyledAccountInputBox = styled.div<{ $disabled: boolean; $error: boolean }>(
  (props) => ({
    display: 'flex',
    alignItems: 'center',
    gap: '12px',
    height: '64px',
    padding: '0 16px',
    border: `1px solid ${props.$error ? colors.nosePink : colors.controlOutline}`,
    borderRadius: '4px',
    backgroundColor: colors.panel,
    '&:focus-within:has(input:focus)': {
      borderColor: props.$error ? colors.nosePink : colors.hatYellow,
    },
    '& > input': {
      opacity: props.$disabled ? 0.6 : 1,
    },
  }),
);

// All digits have the same width, so they stay in place while a number is typed.
export const StyledInput = styled(FormattableTextInput)<{ $hidden: boolean }>((props) => ({
  ...krtekType.title,
  flex: 1,
  minWidth: 0,
  height: '100%',
  padding: 0,
  border: 'none',
  fontSize: '20px',
  lineHeight: '26px',
  fontVariantNumeric: 'tabular-nums',
  color: colors.ink,
  caretColor: colors.hatYellow,
  backgroundColor: 'transparent',
  WebkitTextSecurity: props.$hidden ? 'disc' : 'none',
  '&&::placeholder': {
    fontWeight: 400,
    color: colors.value,
  },
}));

export const StyledIconButton = styled.button({
  flex: 'none',
  borderRadius: '50%',
  color: colors.ink,
  '&:not(:disabled):hover': {
    color: colors.hatYellow,
  },
  '&:disabled': {
    opacity: 0.36,
  },
});

// Always has the height of a line, so that the button below stays in place.
export const StyledStatus = styled.div<{ $error: boolean }>(krtekType.text, (props) => ({
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  minHeight: '20px',
  paddingLeft: '4px',
  color: props.$error ? colors.nosePink : colors.value,
}));

export const StyledSavedAccountSlot = styled.div({
  display: 'flex',
  height: '48px',
});

export const StyledSavedAccount = styled.div({
  display: 'flex',
  alignItems: 'center',
  border: `1px solid ${colors.edge}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
});

export const StyledSavedAccountButton = styled.button(krtekType.noticeTitle, {
  height: '100%',
  padding: '0 12px 0 16px',
  borderRadius: '15px 0 0 15px',
  color: colors.ink,
  fontVariantNumeric: 'tabular-nums',
  '&:not(:disabled):hover': {
    color: colors.hatYellow,
  },
  '&:disabled': {
    opacity: 0.36,
  },
});

export const StyledForgetButton = styled(StyledIconButton)({
  height: '100%',
  padding: '0 14px 0 12px',
  borderRadius: '0 15px 15px 0',
});

export const StyledOr = styled.div(krtekType.text, {
  display: 'flex',
  alignItems: 'center',
  gap: '16px',
  color: colors.ink,
  '&::before, &::after': {
    content: '""',
    flex: 1,
    borderTop: `1px solid ${colors.controlOutline}`,
  },
});

export const StyledBlockMessage = styled.div({
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
  padding: '16px',
  border: `1px solid ${colors.nosePinkAlpha30}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
});
