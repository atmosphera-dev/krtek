import { useSelector } from '../../../../../../../redux/store';
import {
  DefaultLaunchFooter,
  MacOsPermissionFooter,
  RestartDaemonFooter,
  ServiceOffFooter,
} from '../../..';

export const useContent = () => {
  const platform = window.env.platform;
  const daemonAllowed = useSelector((state) => state.userInterface.daemonAllowed);
  const serviceTurnedOff = useSelector((state) => state.userInterface.serviceTurnedOff);
  if (serviceTurnedOff) return <ServiceOffFooter />;
  if (platform === 'darwin' && daemonAllowed === false) return <MacOsPermissionFooter />;
  if (platform === 'win32') return <RestartDaemonFooter />;
  return <DefaultLaunchFooter />;
};
