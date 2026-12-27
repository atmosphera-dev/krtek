import React from 'react';
import styled, { css } from 'styled-components';

import { colors } from '../../../../foundations';
import { useSwitchContext } from '../../SwitchContext';
import { useBackgroundColor, useBorderColor } from './hooks';

// The same switch as in `SwitchRow`: 52 x 32, with a thumb that grows when it is on.

export type SwitchInputProps = React.ComponentPropsWithRef<'input'>;

export const StyledSwitchInput = styled.input<{
  $borderColor: string;
  $indicatorColor?: string;
  $checked?: boolean;
}>`
  ${({ $borderColor, $indicatorColor, $checked }) => {
    return css`
      --transition-duration: 0.15s;

      appearance: none;

      margin: 0;
      padding: 0;
      background: ${$checked ? colors.hatYellow : colors.black};

      box-sizing: border-box;
      display: inline-block;
      vertical-align: middle;

      position: relative;
      display: flex;
      align-items: center;
      flex: none;
      width: 52px;
      height: 32px;
      border: 2px solid ${$borderColor};
      border-radius: 100px;
      transition:
        border-color var(--transition-duration) ease-out,
        background-color var(--transition-duration) ease-out;

      &&:disabled:checked {
        opacity: 0.36;
      }

      &&:disabled:not(:checked)::before {
        opacity: 0.2;
      }

      &&:focus-visible {
        outline: 2px solid ${colors.white};
        outline-offset: 2px;
      }

      &&::before {
        content: '';
        position: absolute;
        left: 0;
        background-color: ${$indicatorColor};

        min-width: 24px;
        width: 24px;
        aspect-ratio: 1 / 1;
        border-radius: 50%;

        transform-origin: center;
        transition:
          transform var(--transition-duration) ease-out,
          background-color var(--transition-duration) linear;
        transform: ${$checked ? 'translateX(22px)' : 'translateX(2px) scale(0.6667)'};
      }
    `;
  }}
`;

export function SwitchInput(props: SwitchInputProps) {
  const { inputId, checked, onCheckedChange, descriptionId, disabled } = useSwitchContext();
  const backgroundColor = useBackgroundColor();
  const borderColor = useBorderColor();

  const handleChange = React.useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      onCheckedChange?.(e.target.checked);
    },
    [onCheckedChange],
  );

  return (
    <StyledSwitchInput
      id={inputId}
      type="checkbox"
      role="switch"
      checked={checked}
      disabled={disabled}
      onChange={handleChange}
      aria-describedby={descriptionId}
      $checked={checked}
      $borderColor={colors[borderColor]}
      $indicatorColor={colors[backgroundColor]}
      {...props}
    />
  );
}
