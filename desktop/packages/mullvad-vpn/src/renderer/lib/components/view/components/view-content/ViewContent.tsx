import styled from 'styled-components';

import { spacings } from '../../../../foundations';
import { Flex, FlexProps } from '../../../flex';

export type ViewContentProps = FlexProps;

export const StyledViewContent = styled(Flex)`
  box-sizing: border-box;
  height: 100%;
  margin-bottom: ${spacings.medium};
`;

// The same space above and below as in the pages of `features/shell`.
export function ViewContent({ padding = { top: 'tiny' }, ...props }: ViewContentProps) {
  return <StyledViewContent flexDirection="column" flexGrow={1} padding={padding} {...props} />;
}
