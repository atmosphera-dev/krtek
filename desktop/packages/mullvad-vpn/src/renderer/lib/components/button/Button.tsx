import React from 'react';
import styled, { css } from 'styled-components';

import { colors, Radius, spacings } from '../../foundations';
import { TransientProps } from '../../types';
import { ButtonProvider } from './ButtonContext';
import {
  ButtonIcon,
  ButtonSpinner,
  ButtonText,
  StyledButtonIcon,
  StyledButtonSpinner,
  StyledButtonText,
} from './components';

export type ButtonColors = 'neutral' | 'success' | 'destructive';
export type ButtonVariants = 'primary' | 'secondary';

export type ButtonProps = React.ComponentPropsWithRef<'button'> & {
  color?: ButtonColors;
  variant?: ButtonVariants;
  width?: 'fill' | 'fit';
};

const styles = {
  radius: Radius.radiusFull,
  variants: {
    neutral: {
      color: colors.blue,
      hover: colors.whiteOnBlue10,
      pressed: colors.whiteOnBlue20,
      disabled: colors.blue,
    },
    success: {
      color: colors.green,
      hover: colors.green80,
      pressed: colors.green80,
      disabled: colors.blue,
    },
    destructive: {
      color: colors.red,
      hover: colors.red80,
      pressed: colors.red80,
      disabled: colors.blue,
    },
  },
};

// A button that is only outlined, like Cancel next to Save.
const outlined = {
  color: colors.controlOutline,
  hover: colors.chevron,
  pressed: colors.value,
  disabled: colors.edge,
};

type StyledButtonProps = TransientProps<Required<Pick<ButtonProps, 'variant' | 'color' | 'width'>>>;

export const StyledButton = styled.button<StyledButtonProps>`
  ${({ $width, $color, $variant }) => {
    const variant =
      $variant === 'secondary' && $color === 'neutral' ? outlined : styles.variants[$color];
    const backgroundOrBorderColor = $variant === 'primary' ? 'background' : 'border-color';

    return css`
      --color: ${variant.color};
      --hover: ${variant.hover};
      --pressed: ${variant.pressed};
      --disabled: ${variant.disabled};
      --radius: ${styles.radius};
      --transition-duration: 0.15s;

      display: flex;
      align-items: center;
      padding: ${spacings.tiny} ${spacings.medium};
      gap: ${spacings.small};
      overflow-wrap: anywhere;
      text-align: center;

      min-height: 44px;
      min-width: 60px;
      border-radius: var(--radius);

      ${backgroundOrBorderColor}: var(--color);

      // Add border if secondary appearance
      ${() => {
        if ($variant === 'secondary') {
          return css`
            border: 1px solid var(--color);
            background: transparent;
          `;
        }
        return null;
      }}

      ${() => {
        if ($width === 'fill') {
          return css`
            width: 100%;
          `;
        } else if ($width === 'fit') {
          return css`
            width: fit-content;
            max-width: 100%;
          `;
        }
        return null;
      }}

      @media (prefers-reduced-motion: no-preference) {
        transition: ${backgroundOrBorderColor} var(--transition-duration) ease;
      }

      // Yellow and pink buttons are light, so what is on them is black.
      ${() => {
        if ($variant === 'primary' && $color !== 'neutral') {
          return css`
            &:not(:disabled) ${StyledButtonText} {
              color: ${colors.black};
            }
            &:not(:disabled) ${StyledButtonIcon} {
              background-color: ${colors.black};
            }
          `;
        }
        return null;
      }}

      &:not(:disabled):hover {
        --transition-duration: 0s;
        ${backgroundOrBorderColor}: var(--hover);
      }

      &:not(:disabled):active {
        --transition-duration: 0s;
        ${backgroundOrBorderColor}: var(--pressed);
      }

      &:disabled {
        ${backgroundOrBorderColor}: var(--disabled);
      }

      &:focus-visible {
        outline: 2px solid ${colors.white};
        outline-offset: 2px;
      }

      justify-content: space-between;
      &:has(${StyledButtonText}:only-child) {
        justify-content: center;
      }
      &:has(${StyledButtonText} + :is(${StyledButtonSpinner}, ${StyledButtonIcon})) {
        &::before {
          content: '';
          display: inline-block;
          width: 24px;
        }
      }
      &:has(:is(${StyledButtonIcon}, ${StyledButtonSpinner}) + ${StyledButtonText}) {
        &::after {
          content: '';
          display: inline-block;
          width: 24px;
        }
      }
      &:has(
          :is(${StyledButtonIcon}, ${StyledButtonSpinner})
            + ${StyledButtonText}
            + :is(${StyledButtonIcon}, ${StyledButtonSpinner})
        ) {
        &::before {
          display: none;
        }
        &::after {
          display: none;
        }
      }
    `;
  }}
`;

function Button({
  children,
  disabled = false,
  variant = 'primary',
  color = 'neutral',
  width = 'fill',
  ...props
}: ButtonProps) {
  return (
    <ButtonProvider disabled={disabled}>
      <StyledButton disabled={disabled} $variant={variant} $color={color} $width={width} {...props}>
        {children}
      </StyledButton>
    </ButtonProvider>
  );
}

const ButtonNamespace = Object.assign(Button, {
  Text: ButtonText,
  Icon: ButtonIcon,
  Spinner: ButtonSpinner,
});

export { ButtonNamespace as Button };
