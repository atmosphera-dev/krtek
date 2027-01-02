import styled from 'styled-components';

import { spacings } from '../../../../../../foundations';
import type { FlexProps } from '../../../../../flex';
import { StyledText } from '../../../../../text';

export type ListItemItemActionGroupProps = FlexProps;

export const StyledListItemItemActionGroup = styled.div`
  display: flex;
  flex-shrink: 0;
  align-items: center;
  gap: ${spacings.small};
  max-width: 60%;
  margin-right: ${spacings.small};

  // A text has no space around it like an icon has, so it stays further away from the edge.
  &&:has(> ${StyledText}:only-child) {
    margin-right: ${spacings.medium};
  }
`;

export const ListItemItemActionGroup = (props: ListItemItemActionGroupProps) => {
  return <StyledListItemItemActionGroup {...props} />;
};
