import React from 'react';
import { useParams } from 'react-router';

import { messages } from '../../../../shared/gettext';
import { LocalNetworkAccess } from '../../../../shared/private-networks/types';
import { useLocalNetworkAccess } from '../../../features/private-networks/hooks';
import { Page } from '../../../features/shell';
import { SplitDnsEditorPage } from '../../../features/split-dns';

export function SplitDnsEditorView() {
  const { turnOn } = useParams<{ turnOn?: string }>();
  const { policy } = useLocalNetworkAccess();
  const [opened, setOpened] = React.useState<LocalNetworkAccess>();

  // The editor compares with the settings that it opened with.
  if (opened === undefined && policy !== undefined) {
    setOpened(policy);
  }

  return opened ? (
    <SplitDnsEditorPage opened={opened} turnOn={turnOn !== undefined} />
  ) : (
    <Page title={messages.pgettext('split-dns-feature', 'Edit Split DNS')}>{null}</Page>
  );
}
