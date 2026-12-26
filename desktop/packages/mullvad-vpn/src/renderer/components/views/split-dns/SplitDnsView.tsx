import React from 'react';

import { messages } from '../../../../shared/gettext';
import { LocalNetworkAccess, LocalRule } from '../../../../shared/private-networks/types';
import { RoutePath } from '../../../../shared/routes';
import { RuleEditorPage } from '../../../features/local-network';
import { useSplitDns } from '../../../features/private-networks/hooks';
import { hasSplitDnsSettings } from '../../../features/private-networks/utils/policy';
import { SplitDnsDraft } from '../../../features/private-networks/utils/split-dns-draft';
import { Page } from '../../../features/shell';
import { SplitDnsEditorPage, SplitDnsSetup, SplitDnsSummary } from '../../../features/split-dns';
import { useHistory } from '../../../lib/history';
import { Note } from '../../../lib/krtek';
import { generateRoutePath } from '../../../lib/routeHelpers';

/** Old settings can be turned on without a connection. Only a new rule repairs them, in two steps. */
type Repair = {
  /** The settings when the repair started. Both steps compare with these to find a conflict. */
  opened: LocalNetworkAccess;
  draft?: SplitDnsDraft;
} & ({ step: 'rule'; rule?: LocalRule } | { step: 'split-dns'; rule: LocalRule });

export function SplitDnsView() {
  const history = useHistory();
  const splitDns = useSplitDns();
  const { policy, condition, conditionText, needsConnection, needsRepair } = splitDns;
  const setup = useFirstSetup(splitDns);
  const [repair, setRepair] = React.useState<Repair>();

  const addRule = React.useCallback(() => {
    if (needsRepair && policy) {
      setRepair({ step: 'rule', opened: policy });
    } else {
      history.push(generateRoutePath(RoutePath.localNetworkRule, {}));
    }
  }, [needsRepair, policy, history]);
  const stopRepair = React.useCallback(() => setRepair(undefined), []);
  const stageRule = React.useCallback(
    (rule: LocalRule) => setRepair((repair) => repair && { ...repair, step: 'split-dns', rule }),
    [],
  );
  const editStagedRule = React.useCallback(
    (draft: SplitDnsDraft) => setRepair((repair) => repair && { ...repair, step: 'rule', draft }),
    [],
  );

  if (setup.opened) {
    return <SplitDnsEditorPage opened={setup.opened} onSaved={setup.finish} />;
  } else if (repair?.step === 'rule') {
    return (
      <RuleEditorPage
        original={repair.rule}
        // Leaving also drops the rule and the fields of the other step.
        dirty={repair.rule !== undefined}
        onStage={stageRule}
        onClose={stopRepair}
      />
    );
  } else if (repair) {
    return (
      <SplitDnsEditorPage
        opened={repair.opened}
        stagedRule={repair.rule}
        draft={repair.draft}
        onEditStagedRule={editStagedRule}
        onSaved={stopRepair}
        onClose={stopRepair}
      />
    );
  }

  const canShow = condition === 'ready' || condition === 'split-dns-invalid';
  return (
    <Page title={messages.pgettext('split-dns-feature', 'Split DNS')}>
      {!canShow && conditionText && <Note $color="nosePink">{conditionText}</Note>}
      {canShow && policy && needsConnection && (
        <SplitDnsSetup repairing={hasSplitDnsSettings(policy)} onAddRule={addRule} />
      )}
      {canShow && policy && !needsConnection && hasSplitDnsSettings(policy) && (
        <SplitDnsSummary splitDns={splitDns} />
      )}
    </Page>
  );
}

/**
 * The first setup is the page itself. It opens once there is something to set up, and then stays
 * until it is saved, also when the settings change in the meantime.
 */
function useFirstSetup({ policy, needsSetup }: ReturnType<typeof useSplitDns>) {
  const [opened, setOpened] = React.useState<LocalNetworkAccess>();
  // Saving can be over a moment before the new settings are here.
  const [savedOver, setSavedOver] = React.useState<string>();

  if (needsSetup && opened === undefined && policy && policy.snapshot !== savedOver) {
    setOpened(policy);
  }

  const snapshot = policy?.snapshot;
  const finish = React.useCallback(() => {
    setSavedOver(snapshot);
    setOpened(undefined);
  }, [snapshot]);

  return { opened, finish };
}
