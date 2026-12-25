import styled, { css } from 'styled-components';

import { colors } from '../../../../../../foundations';
import { useListItemBackgroundColor } from '../../../../hooks';
import { ListItemTrailingActionIcon } from './components';

export type ListItemTrailingActionProps = React.ComponentPropsWithRef<'div'>;

export const StyledListItemTrailingAction = styled.div<{ $backgroundColor: string }>`
  ${({ $backgroundColor }) => {
    return css`
      display: grid;
      place-items: center;
      width: 48px;

      background-color: ${$backgroundColor};
      border: solid ${colors.edge};
      border-width: 1px 0;
    `;
  }}
`;

function ListItemTrailingAction({ children, ...props }: ListItemTrailingActionProps) {
  const backgroundColor = useListItemBackgroundColor();
  return (
    <StyledListItemTrailingAction $backgroundColor={backgroundColor} {...props}>
      {children}
    </StyledListItemTrailingAction>
  );
}

const ListItemTrailingActionNamespace = Object.assign(ListItemTrailingAction, {
  Icon: ListItemTrailingActionIcon,
});

export { ListItemTrailingActionNamespace as ListItemTrailingAction };
