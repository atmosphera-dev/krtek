import React from 'react';

import log from '../../../shared/logging';
import { useAppContext } from '../../context';
import { useTemporaryText } from '../wireguard/hooks';
import { MullvadAction, mullvadActionProblemText } from './utils/mullvad-action';

interface MullvadActionContextValue {
  /** Never rejects. What went wrong is in `problemText`. */
  runMullvad: (action: MullvadAction) => Promise<void>;
  /** Why the last action did nothing. The left column shows it for a while, on every page. */
  problemText?: string;
}

const MullvadActionContext = React.createContext<MullvadActionContextValue | undefined>(undefined);

export function useMullvadAction(): MullvadActionContextValue {
  const context = React.useContext(MullvadActionContext);
  if (!context) {
    throw new Error('useMullvadAction must be used within a MullvadActionProvider');
  }
  return context;
}

/** Shows that turning Mullvad on or off didn't work. The main process has tried for a while then. */
export function MullvadActionProvider({ children }: React.PropsWithChildren) {
  const { connectTunnel, disconnectTunnel, reconnectTunnel } = useAppContext();
  const [failed, setFailed] = React.useState<MullvadAction>();
  const latest = React.useRef(0);

  const runMullvad = React.useCallback(
    async (action: MullvadAction) => {
      latest.current += 1;
      const current = latest.current;
      setFailed(undefined);
      const run = {
        connect: connectTunnel,
        disconnect: () => disconnectTunnel('gui-disconnect-button'),
        reconnect: reconnectTunnel,
      }[action];
      try {
        await run();
      } catch (e) {
        const error = e as Error;
        log.error(`Failed to ${action} the tunnel: ${error.message}`);
        if (current === latest.current) {
          setFailed(action);
        }
      }
    },
    [connectTunnel, disconnectTunnel, reconnectTunnel],
  );

  const problemText = useTemporaryText(failed && mullvadActionProblemText(failed));
  const value = React.useMemo(() => ({ runMullvad, problemText }), [runMullvad, problemText]);

  return <MullvadActionContext.Provider value={value}>{children}</MullvadActionContext.Provider>;
}
