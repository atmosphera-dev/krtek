import styled from 'styled-components';

import { Text, TextProps } from '../../../text';

export type AlertTextProps = TextProps;

const StyledText = styled(Text)`
  && {
    font-size: 15px;
    line-height: 21px;
  }
`;

export function AlertText({ children, ...props }: AlertTextProps) {
  return (
    <StyledText variant="labelTiny" color="whiteAlpha60" {...props}>
      {children}
    </StyledText>
  );
}
