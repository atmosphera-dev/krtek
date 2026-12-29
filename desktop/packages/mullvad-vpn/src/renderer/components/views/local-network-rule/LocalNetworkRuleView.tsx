import React from 'react';
import { useParams } from 'react-router';

import { messages } from '../../../../shared/gettext';
import { LocalRule } from '../../../../shared/private-networks/types';
import { RuleEditorPage } from '../../../features/local-network';
import { useLocalNetworkAccess } from '../../../features/private-networks/hooks';
import { ruleWithKey } from '../../../features/private-networks/utils/policy';
import { Page } from '../../../features/shell';
import { usePopOrMain } from '../../../history/hooks';

export function LocalNetworkRuleView() {
  const { id } = useParams<{ id?: string }>();
  const { policy } = useLocalNetworkAccess();
  const back = usePopOrMain();

  // The rule as it was when the editor opened. It stays when the rule changes or goes away.
  const [original, setOriginal] = React.useState<LocalRule>();
  const stored = policy && id ? ruleWithKey(policy.rules, id) : undefined;
  if (original === undefined && stored !== undefined) {
    setOriginal(stored);
  }

  // A page that was restored after a restart can be about a rule that no longer exists.
  const isGone = id !== undefined && original === undefined && policy !== undefined && !stored;
  React.useEffect(() => {
    if (isGone) {
      back();
    }
  }, [isGone, back]);

  if (id === undefined) {
    return <RuleEditorPage />;
  }
  return original ? (
    <RuleEditorPage original={original} />
  ) : (
    <Page title={messages.pgettext('local-network-rules-feature', 'Edit rule')}>{null}</Page>
  );
}
