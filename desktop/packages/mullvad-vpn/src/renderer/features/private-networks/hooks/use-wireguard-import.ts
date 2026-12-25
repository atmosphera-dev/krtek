import { useCallback, useEffect, useState } from 'react';

import { ManualTunnelInput } from '../../../../shared/private-networks/types';
import { useAppContext } from '../../../context';
import { useSelector } from '../../../redux/store';
import { canSaveImport, importProblem, ImportSession } from '../utils/import-session';
import { hasSplitDnsSettings } from '../utils/policy';
import { defaultRoutes, initialRanges, rangeRowProblem } from '../utils/ranges';
import { Row } from '../utils/rows';
import { previewedTunnel, splitDnsPaths } from '../utils/split-dns-draft';
import { importErrorText, importSaveErrorText, problemText } from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { useObservable } from './use-observable';

/**
 * Adding a tunnel, from reading the configuration to the review page. Use it in the one component
 * that stays mounted for both; unmounting it cancels the import.
 *
 * What the user pastes or types belongs in the local state of its text field and nowhere else.
 */
export function useWireGuardImport() {
  const { privateNetworks, showOpenDialog } = useAppContext();
  const { policy } = useLocalNetworkAccess();
  const support = useSelector((state) => state.privateNetworks.support.importTunnel);
  const [session] = useState(() => new ImportSession(privateNetworks));
  const state = useObservable(session);
  const { preview, failure } = state;

  useEffect(() => session.cancel, [session]);

  const previewText = useCallback(
    (text: string) => session.preview({ type: 'text', text }),
    [session],
  );
  const previewManual = useCallback(
    (input: ManualTunnelInput) => session.preview({ type: 'manual', input }),
    [session],
  );
  /** Asks for a .conf file or a picture of a QR code. Resolves to false if none was chosen. */
  const previewFile = useCallback(async (): Promise<boolean> => {
    const { filePaths } = await showOpenDialog({ properties: ['openFile'] });
    if (filePaths.length === 0) {
      return false;
    }
    await session.preview({ type: 'file', path: filePaths[0] });
    return true;
  }, [session, showOpenDialog]);

  const setUseSplitDns = useCallback(
    (useSplitDns: boolean) => policy && session.setUseSplitDns(useSplitDns, policy),
    [session, policy],
  );
  const save = useCallback(
    async () => (policy ? session.confirm(policy) : false),
    [session, policy],
  );

  const problem = policy && preview && importProblem(state, policy);
  const errorText = failure && (preview ? importSaveErrorText : importErrorText)(failure);

  return {
    ...state,
    /** `unsupported` is normal for now: dim the choices and show `unsupportedText`. */
    support,
    unsupportedText: problemText('unsupported'),
    errorText: errorText ?? (problem && problemText(problem)),
    canSave: policy !== undefined && canSaveImport(state, policy),
    // The review page.
    defaultRoutes: preview ? defaultRoutes(preview.peerAllowedIps) : [],
    /** The range that Krtek suggested because the profile has none, to be marked as such. */
    suggestedRange:
      preview?.routedPrefixes.length === 0 ? initialRanges(preview).at(0) : undefined,
    rangeProblemText,
    canUseSplitDns: policy?.supportsSplitDnsPaths ?? false,
    /** Saving replaces split DNS settings that are already there, which the page has to say. */
    replacesSplitDns: policy !== undefined && hasSplitDnsSettings(policy),
    splitDnsTunnel: preview && previewedTunnel(preview),
    splitDnsRules: policy?.rules ?? [],
    splitDnsPaths: splitDnsPaths(true, (policy?.rules.length ?? 0) > 0, true),
    previewText,
    previewManual,
    previewFile,
    setRanges: session.setRanges,
    setUseSplitDns,
    updateSplitDns: session.updateSplitDns,
    save,
    cancel: session.cancel,
  };
}

function rangeProblemText(row: Row): string | undefined {
  const problem = rangeRowProblem(row.text);
  return problem && problemText(problem);
}
