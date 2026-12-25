import React from 'react';
import styled from 'styled-components';

import { colors } from '../../../../foundations';
import { StyledButton } from '../../../button';
import { Flex, FlexProps } from '../../../flex';

export type DialogButtonGroupProps = FlexProps;

const StyledButtonGroup = styled(Flex)`
  && {
    margin-top: 10px;
  }
`;

// Two buttons of the same width. The one that changes nothing is outlined.
const StyledButtonPair = styled(StyledButtonGroup)`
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

// The dialogs name the button that does something first. In a pair it is on the right, like in the
// Android app, and that is also the order for the keyboard.
export function DialogButtonGroup({ children, ...props }: DialogButtonGroupProps) {
  const buttons = React.Children.toArray(children);

  if (buttons.length === 2) {
    return <StyledButtonPair {...props}>{buttons.reverse()}</StyledButtonPair>;
  }

  return (
    <StyledButtonGroup flexDirection="column" gap="small" {...props}>
      {buttons}
    </StyledButtonGroup>
  );
}
