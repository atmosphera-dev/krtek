import React from 'react';
import styled, { css } from 'styled-components';

import {
  colors,
  fontFamilies,
  fontSizes,
  lineHeights,
  Radius,
  spacings,
} from '../../../../foundations';
import { TextFieldProps, useTextFieldContext } from '../../';

export type TextFieldInputProps = Omit<React.ComponentPropsWithRef<'input'>, 'children'>;

const variants = {
  primary: {
    padding: `${spacings.small} 12px`,
    height: '40px',
    borderRadius: Radius.radius12,
    background: colors.black,
    outline: colors.controlOutline,
  },
  secondary: {
    padding: `${spacings.tiny} ${spacings.medium}`,
    height: '48px',
    borderRadius: Radius.radius16,
    background: colors.panel,
    outline: colors.edge,
  },
};

export const StyledTextFieldInput = styled.input<{ $variant?: TextFieldProps['variant'] }>`
  ${({ $variant = 'primary' }) => {
    const variant = variants[$variant];
    return css`
      all: unset;
      box-sizing: border-box;
      height: ${variant.height};

      color: ${colors.white};
      background-color: ${variant.background};
      padding: ${variant.padding};
      border-radius: ${variant.borderRadius};
      font-family: ${fontFamilies['--font-family-open-sans']};
      font-size: ${fontSizes['--font-size-medium']};
      line-height: ${lineHeights['--line-height-medium']};
      outline: 1px solid ${variant.outline};
      outline-offset: -1px;
      width: 100%;

      &&::placeholder {
        color: ${colors.whiteAlpha60};
      }

      &&:disabled {
        color: ${colors.whiteAlpha20};
        outline-color: ${colors.edge};
      }

      &&:disabled::placeholder {
        color: ${colors.whiteAlpha20};
      }

      &&[aria-invalid='true'] {
        outline-color: ${colors.newRed};
      }

      &&:not(:disabled):not([aria-invalid='true']):hover {
        outline-color: ${colors.chevron};
      }
      &&:not(:disabled):focus-visible {
        outline-width: 2px;
        outline-offset: -2px;
      }
      &&:not(:disabled):not([aria-invalid='true']):focus-visible {
        outline-color: ${colors.hatYellow};
      }
    `;
  }}
`;

export function TextFieldInput(props: TextFieldInputProps) {
  const { value, variant, disabled, invalid, onValueChange, labelId, descriptionId } =
    useTextFieldContext();

  const handleChange = React.useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => {
      onValueChange?.(event.target.value);
    },
    [onValueChange],
  );

  return (
    <StyledTextFieldInput
      type="text"
      value={value}
      disabled={disabled}
      aria-invalid={invalid}
      onChange={handleChange}
      aria-labelledby={labelId}
      aria-describedby={descriptionId}
      $variant={variant}
      {...props}
    />
  );
}
