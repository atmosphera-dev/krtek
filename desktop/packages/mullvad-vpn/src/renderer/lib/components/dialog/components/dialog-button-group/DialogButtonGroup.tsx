import React from 'react';
import styled, { css } from 'styled-components';

import { colors } from '../../../../foundations';
import { StyledButton } from '../../../button';
import { Flex, FlexProps } from '../../../flex';

export type DialogButtonGroupProps = FlexProps;

// Two buttons of the same width. The one that changes nothing is outlined.
const pairStyles = css`
  && {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  && > ${StyledButton}:first-child {
    background: transparent;
    border: 1px solid ${colors.controlOutline};

    &:not(:disabled):hover {
      background: ${colors.whiteOnBlue10};
    }
  }
`;

const StyledButtonGroup = styled(Flex)<{ $pair: boolean }>`
  && {
    margin-top: 10px;
  }

  ${({ $pair }) => $pair && pairStyles}
`;

// The dialogs name the button that does something first. In a pair it is on the right, like in the
// Android app, and that is also the order for the keyboard.
export function DialogButtonGroup({ children, ...props }: DialogButtonGroupProps) {
  const buttons = React.Children.toArray(children);
  const pair = buttons.length === 2;

  return (
    <StyledButtonGroup flexDirection="column" gap="small" $pair={pair} {...props}>
      {pair ? buttons.reverse() : buttons}
    </StyledButtonGroup>
  );
}
