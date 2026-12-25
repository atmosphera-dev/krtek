import React from 'react';
import styled from 'styled-components';

import { colors, krtekRadius, krtekType } from '../foundations';
import { MaterialIcon } from './MaterialIcon';
import { Note } from './Texts';

const HEIGHT = '56px';

const smallLabel = {
  ...krtekType.text,
  fontSize: '12px',
  lineHeight: '16px',
  whiteSpace: 'nowrap',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
} as const;

const StyledField = styled.div({
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
  minWidth: 0,
});

const StyledLine = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
});

const StyledInput = styled.input(krtekType.body, {
  width: '100%',
  height: '100%',
  minWidth: 0,
  padding: 0,
  border: 'none',
  outline: 'none',
  backgroundColor: 'transparent',
  color: colors.ink,
  caretColor: colors.hatYellow,
  textOverflow: 'ellipsis',
  '&::placeholder': {
    color: colors.value,
    opacity: 1,
  },
});

// The label is on the edge of the box, so it needs room above it.
const StyledOutlinedBox = styled.div<{ $invalid: boolean }>((props) => ({
  position: 'relative',
  flex: 1,
  minWidth: 0,
  height: HEIGHT,
  marginTop: '8px',
  padding: '0 16px',
  border: '1px solid',
  borderColor: props.$invalid ? colors.nosePink : colors.edge,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
  '&:focus-within': {
    borderColor: props.$invalid ? colors.nosePink : colors.hatYellow,
  },
  '&:has(:disabled)': {
    opacity: 0.36,
  },
}));

const StyledOutlinedLabel = styled.label(smallLabel, {
  position: 'absolute',
  top: '-9px',
  left: '12px',
  maxWidth: 'calc(100% - 24px)',
  padding: '0 4px',
  borderRadius: '4px',
  backgroundColor: colors.black,
  color: colors.value,
});

// Next to the box and not next to the box with its label.
const StyledRemoveButton = styled.button({
  flex: 'none',
  marginTop: '8px',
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

export interface FieldProps
  extends Pick<
    React.ComponentPropsWithRef<'input'>,
    'disabled' | 'maxLength' | 'onPaste' | 'placeholder' | 'ref'
  > {
  label: string;
  value: string;
  onValueChange: (value: string) => void;
  'data-testid'?: string;
}

export interface OutlinedFieldProps extends FieldProps {
  /** Takes the place of `hint` while the value is wrong. */
  problemText?: string;
  hint?: string;
  /** For a field that can be removed. The button stays in place when there is nothing to remove. */
  remove?: { label: string; disabled: boolean; onClick: () => void };
}

const plainInput = {
  type: 'text',
  autoComplete: 'off',
  autoCorrect: 'off',
  autoCapitalize: 'off',
  spellCheck: false,
} as const;

function useValueChange(onValueChange: (value: string) => void) {
  return React.useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => onValueChange(event.target.value),
    [onValueChange],
  );
}

// A field for addresses, ranges and domains.
export function OutlinedField({
  label,
  onValueChange,
  problemText,
  hint,
  remove,
  ...props
}: OutlinedFieldProps) {
  const id = React.useId();
  const hintId = React.useId();
  const onChange = useValueChange(onValueChange);
  const hintText = problemText ?? hint;

  return (
    <StyledField>
      <StyledLine>
        <StyledOutlinedBox $invalid={problemText !== undefined}>
          <StyledOutlinedLabel htmlFor={id}>{label}</StyledOutlinedLabel>
          <StyledInput
            {...plainInput}
            {...props}
            id={id}
            onChange={onChange}
            aria-invalid={problemText !== undefined}
            aria-describedby={hintText && hintId}
          />
        </StyledOutlinedBox>
        {remove && (
          <StyledRemoveButton
            type="button"
            aria-label={remove.label}
            disabled={remove.disabled}
            onClick={remove.onClick}>
            <MaterialIcon name="close" />
          </StyledRemoveButton>
        )}
      </StyledLine>
      {hintText && (
        <Note id={hintId} $color={problemText ? 'nosePink' : 'value'}>
          {hintText}
        </Note>
      )}
    </StyledField>
  );
}

// Next to a button it takes the width that is left. The height is the same with and without a value.
const StyledFilledBox = styled.div<{ $invalid: boolean }>((props) => ({
  position: 'relative',
  flex: '1 1 auto',
  minWidth: 0,
  height: HEIGHT,
  minHeight: HEIGHT,
  borderBottom: `1px solid ${props.$invalid ? colors.nosePink : colors.value}`,
  borderRadius: '4px 4px 0 0',
  backgroundColor: colors.panel,
  '&:focus-within': {
    borderBottomColor: props.$invalid ? colors.nosePink : colors.hatYellow,
    boxShadow: `inset 0 -1px ${props.$invalid ? colors.nosePink : colors.hatYellow}`,
  },
  '&:has(:disabled)': {
    opacity: 0.36,
  },
}));

const StyledFilledLabel = styled.label<{ $invalid: boolean }>(smallLabel, (props) => ({
  position: 'absolute',
  top: '7px',
  left: '16px',
  maxWidth: 'calc(100% - 32px)',
  color: props.$invalid ? colors.nosePink : colors.ink,
  pointerEvents: 'none',
}));

// While the field is empty the label is where the value goes. It never changes the size of the box.
const StyledFilledInput = styled(StyledInput)({
  padding: '20px 16px 4px',
  '&::placeholder': {
    color: 'transparent',
  },
  '&:placeholder-shown:not(:focus)': {
    padding: '0 16px',
    '&::placeholder': {
      color: colors.ink,
    },
    '&[aria-invalid="true"]::placeholder': {
      color: colors.nosePink,
    },
    [`& + ${StyledFilledLabel}`]: {
      visibility: 'hidden',
    },
  },
});

export interface FilledFieldProps
  extends Omit<FieldProps, 'placeholder'>,
    Pick<React.ComponentPropsWithRef<'input'>, 'inputMode' | 'onKeyDown' | 'readOnly'> {
  /** Hides what is typed. */
  secret?: boolean;
  /** Takes the place of the label while the value is wrong, so that nothing moves. */
  problemText?: string;
}

// A field for names.
export function FilledField({
  label: normalLabel,
  onValueChange,
  secret = false,
  problemText,
  ...props
}: FilledFieldProps) {
  const id = React.useId();
  const onChange = useValueChange(onValueChange);
  const label = problemText ?? normalLabel;
  const invalid = problemText !== undefined;

  return (
    <StyledFilledBox $invalid={invalid}>
      <StyledFilledInput
        {...plainInput}
        {...props}
        id={id}
        type={secret ? 'password' : 'text'}
        placeholder={label}
        aria-label={label}
        aria-invalid={invalid}
        onChange={onChange}
      />
      <StyledFilledLabel htmlFor={id} $invalid={invalid}>
        {label}
      </StyledFilledLabel>
    </StyledFilledBox>
  );
}
