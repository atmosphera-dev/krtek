import { useSelector } from '../../../../../../../redux/store';
import {
  DefaultLaunchFooter,
  MacOsPermissionFooter,
  MullvadRunningFooter,
  RestartDaemonFooter,
  ServiceOffFooter,
} from '../../..';

export const useContent = () => {
  const platform = window.env.platform;
  const daemonAllowed = useSelector((state) => state.userInterface.daemonAllowed);
  const mullvadRunning = useSelector((state) => state.userInterface.mullvadRunning);
  const serviceTurnedOff = useSelector((state) => state.userInterface.serviceTurnedOff);
  if (mullvadRunning) return <MullvadRunningFooter />;
  if (serviceTurnedOff) return <ServiceOffFooter />;
  if (platform === 'darwin' && daemonAllowed === false) return <MacOsPermissionFooter />;
  if (platform === 'win32') return <RestartDaemonFooter />;
  return <DefaultLaunchFooter />;
};
