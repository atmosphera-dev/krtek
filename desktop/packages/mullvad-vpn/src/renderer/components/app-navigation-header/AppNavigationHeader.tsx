import { NavigationHeader, NavigationHeaderProps } from '../../lib/components';
import { InitialFocus } from '../initial-focus';
import { AppNavigationHeaderInfo } from './components';

export interface NavigationBarProps extends NavigationHeaderProps {
  title: string;
  children?: React.ReactNode;
}

const AppNavigationHeader = ({ title, children, ...props }: NavigationBarProps) => {
  return (
    <NavigationHeader titleVisible {...props}>
      <InitialFocus>
        <NavigationHeader.Title>{title}</NavigationHeader.Title>
      </InitialFocus>
      <NavigationHeader.ButtonGroup justifyContent="flex-end">
        {children}
      </NavigationHeader.ButtonGroup>
    </NavigationHeader>
  );
};

const AppNavigationHeaderNamespace = Object.assign(AppNavigationHeader, {
  IconButton: NavigationHeader.IconButton,
  Info: AppNavigationHeaderInfo,
});

export { AppNavigationHeaderNamespace as AppNavigationHeader };
