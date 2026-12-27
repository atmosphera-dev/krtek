import React from 'react';

import { useWireGuardTunnel } from '../private-networks/hooks';
import { useTemporaryText } from './hooks';
import { getWireGuardSummary, WireGuardSummary } from './utils';

interface WireGuardContextValue {
  wireGuard: WireGuardSummary;
  /** False while there is nothing to switch, or while a change is being saved. */
  canChange: boolean;
  /** The same for turning it on or off. A tunnel without its keys can't be turned on. */
  canSwitch: boolean;
  /** Why the last change was not saved. The left column shows it for a while, on every page. */
  problemText?: string;
  setEnabled: (enabled: boolean) => void;
  setRouteThroughMullvad: (routeThroughMullvad: boolean) => void;
}

const WireGuardContext = React.createContext<WireGuardContextValue | undefined>(undefined);

export function useWireGuard(): WireGuardContextValue {
  const context = React.useContext(WireGuardContext);
  if (!context) {
    throw new Error('useWireGuard must be used within a WireGuardProvider');
  }
  return context;
}

// The one place that switches WireGuard, for the main screen and the WireGuard page.
export function WireGuardProvider({ children }: React.PropsWithChildren) {
  const { tunnel, status, canChange, canSwitch, errorText, setEnabled, setRouteThroughMullvad } =
    useWireGuardTunnel();

  const problemText = useTemporaryText(errorText);
  const wireGuard = React.useMemo(() => getWireGuardSummary(tunnel, status), [tunnel, status]);

  const value = React.useMemo(
    () => ({
      wireGuard,
      canChange,
      canSwitch,
      problemText,
      setEnabled: (enabled: boolean) => void setEnabled(enabled),
      setRouteThroughMullvad: (enabled: boolean) => void setRouteThroughMullvad(enabled),
    }),
    [wireGuard, canChange, canSwitch, problemText, setEnabled, setRouteThroughMullvad],
  );

  return <WireGuardContext.Provider value={value}>{children}</WireGuardContext.Provider>;
}
