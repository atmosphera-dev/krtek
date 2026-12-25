import styled from 'styled-components';

import { colors, spacings } from '../../foundations';
import { TransientProps } from '../../types';
import {
  NavigationHeaderButtonGroup,
  NavigationHeaderIconButton,
  NavigationHeaderTitle,
} from './components';
import { NavigationHeaderProvider } from './NavigationHeaderContext';

export type NavigationHeaderProps = React.PropsWithChildren<{
  titleVisible?: boolean;
}> &
  Pick<React.AriaAttributes, 'aria-live'>;

const StyledHeader = styled.nav<TransientProps<NavigationHeaderProps>>({
  backgroundColor: colors.darkBlue,
});

export const StyledContent = styled.div({
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  height: 'var(--shell-title-bar-height)',
  padding: '0 var(--page-margin-right) 0 calc(var(--page-margin-left) + 4px)',
  gap: spacings.medium,
});

const NavigationHeader = ({ titleVisible, children, ...props }: NavigationHeaderProps) => {
  return (
    <NavigationHeaderProvider titleVisible={!!titleVisible}>
      <StyledHeader {...props}>
        <StyledContent>{children}</StyledContent>
      </StyledHeader>
    </NavigationHeaderProvider>
  );
};

const NavigationHeaderNamespace = Object.assign(NavigationHeader, {
  ButtonGroup: NavigationHeaderButtonGroup,
  IconButton: NavigationHeaderIconButton,
  Title: NavigationHeaderTitle,
});

export { NavigationHeaderNamespace as NavigationHeader };
