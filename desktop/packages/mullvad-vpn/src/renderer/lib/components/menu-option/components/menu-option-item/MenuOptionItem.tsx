import styled from 'styled-components';

import { spacings } from '../../../../foundations';
import { MenuOptionItemIcon, MenuOptionItemLabel } from './components';

export const StyledMenuOptionItem = styled.div`
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px ${spacings.medium};
`;

export type MenuOptionItemProps = React.ComponentPropsWithoutRef<'div'>;

const MenuOptionItem = (props: MenuOptionItemProps) => {
  return <StyledMenuOptionItem {...props} />;
};

const MenuOptionItemNamespace = Object.assign(MenuOptionItem, {
  Icon: MenuOptionItemIcon,
  Label: MenuOptionItemLabel,
});

export { MenuOptionItemNamespace as MenuOptionItem };
