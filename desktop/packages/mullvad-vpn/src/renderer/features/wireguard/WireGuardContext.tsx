import React from 'react';

import { noWireGuard, WireGuardSummary } from './wireguard-summary';

interface WireGuardContextValue {
  wireGuard: WireGuardSummary;
  setEnabled: (enabled: boolean) => void;
}

const WireGuardContext = React.createContext<WireGuardContextValue | undefined>(undefined);

export function useWireGuard(): WireGuardContextValue {
  const context = React.useContext(WireGuardContext);
  if (!context) {
    throw new Error('useWireGuard must be used within a WireGuardProvider');
  }
  return context;
}

// Placeholder until the daemon's WireGuard state is in the store. There is no tunnel, so nothing can
// be switched. The end-to-end tests put every state in through `window.e2e`.
export function WireGuardProvider({ children }: React.PropsWithChildren) {
  const [wireGuard, setWireGuard] = React.useState<WireGuardSummary>(noWireGuard);

  const setEnabled = React.useCallback((enabled: boolean) => {
    setWireGuard((state) =>
      state.tunnel ? { ...state, tunnel: { ...state.tunnel, enabled } } : state,
    );
  }, []);

  React.useEffect(() => {
    if (window.env.e2e) {
      window.e2e.setWireGuard = setWireGuard;
    }
  }, []);

  const value = React.useMemo(() => ({ wireGuard, setEnabled }), [wireGuard, setEnabled]);

  return <WireGuardContext.Provider value={value}>{children}</WireGuardContext.Provider>;
}
