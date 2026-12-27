import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { ImportPreview } from '../../../../shared/private-networks/types';
import {
  Group,
  Note,
  Section,
  SettingSwitchRow,
  SplitDnsFields,
  ValueRow,
} from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useWireGuardImport } from '../../private-networks/hooks';
import { rowTexts } from '../../private-networks/utils/rows';
import { sameValue } from '../../private-networks/utils/same-value';
import { endpointText, ignoredSettings, protocolName, reviewErrorText, valuesText } from '../utils';
import { InsetNote } from './InsetNote';
import { RangeFields } from './RangeFields';

// Turns off everything in it while saving.
const StyledFieldset = styled.fieldset({
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
  minWidth: 0,
  margin: 0,
  padding: 0,
  border: 'none',
});

interface ImportReviewProps {
  preview: ImportPreview;
  wireGuardImport: ReturnType<typeof useWireGuardImport>;
  onSave: () => Promise<boolean>;
  onClose: () => void;
}

/** 3f. The keys are with the daemon by now, and nothing here has ever seen them. */
export function ImportReview({ preview, wireGuardImport, onSave, onClose }: ImportReviewProps) {
  const {
    ranges,
    saving,
    useSplitDns: usesSplitDns,
    canUseSplitDns,
    setUseSplitDns,
  } = wireGuardImport;
  const [firstRanges] = React.useState(() => rowTexts(ranges));
  const ignored = ignoredSettings(preview);

  return (
    <EditorPage
      title={messages.pgettext('wireguard-tunnel-feature', 'Import WireGuard')}
      dirty={usesSplitDns || !sameValue(rowTexts(ranges), firstRanges)}
      saving={saving}
      errorText={reviewErrorText(wireGuardImport.failure, wireGuardImport.errorText)}
      saveText={messages.gettext('Save')}
      canSave={wireGuardImport.canSave}
      onSave={onSave}
      // The page of the new tunnel takes the place of this one.
      onSaved={stay}
      onClose={onClose}>
      <Section>
        <Group>
          <ValueRow
            title={messages.pgettext('wireguard-tunnel-feature', 'Protocol')}
            value={protocolName(preview)}
            data-testid="protocol"
          />
          <ValueRow
            title={messages.pgettext('wireguard-tunnel-feature', 'Peer endpoint')}
            value={endpointText(preview)}
          />
          <ValueRow
            title={messages.pgettext('wireguard-tunnel-feature', 'Tunnel addresses')}
            value={valuesText(preview.addresses)}
          />
        </Group>
        <InsetNote>{messages.pgettext('wireguard-tunnel-feature', 'Keys are hidden.')}</InsetNote>
      </Section>
      <Group>
        <ValueRow
          title={messages.pgettext('wireguard-tunnel-feature', 'Imported DNS')}
          value={valuesText([...preview.dnsServers, ...preview.dnsSearch])}
        />
      </Group>
      <RangeFields
        ranges={ranges}
        defaultRoutes={wireGuardImport.defaultRoutes}
        allowedIps={preview.peerAllowedIps}
        suggestedRange={wireGuardImport.suggestedRange}
        problemText={wireGuardImport.rangeProblemText}
        disabled={saving}
        onChange={wireGuardImport.setRanges}
      />
      <Group>
        <SettingSwitchRow
          title={messages.pgettext('wireguard-tunnel-feature', 'Use for Split DNS')}
          checked={usesSplitDns}
          disabled={saving || !canUseSplitDns}
          onChange={setUseSplitDns}
        />
      </Group>
      {usesSplitDns && wireGuardImport.splitDns && (
        <StyledFieldset disabled={saving}>
          {wireGuardImport.replacesSplitDns && (
            <Note>
              {messages.pgettext(
                'wireguard-tunnel-feature',
                'Saving will update your Split DNS settings.',
              )}
            </Note>
          )}
          <SplitDnsFields
            draft={wireGuardImport.splitDns}
            rules={wireGuardImport.splitDnsRules}
            tunnel={wireGuardImport.splitDnsTunnel}
            paths={wireGuardImport.splitDnsPaths}
            explicitPath
            turnsOn
            onUpdate={wireGuardImport.updateSplitDns}
          />
        </StyledFieldset>
      )}
      {ignored.length > 0 && (
        <Section>
          <Group>
            <ValueRow
              title={messages.pgettext('wireguard-tunnel-feature', 'Unsupported settings')}
              value={valuesText(ignored)}
            />
          </Group>
          <InsetNote>
            {messages.pgettext('wireguard-tunnel-feature', 'These settings are ignored.')}
          </InsetNote>
        </Section>
      )}
      <Note>
        {messages.pgettext('wireguard-tunnel-feature', 'WireGuard stays off until you turn it on.')}
      </Note>
    </EditorPage>
  );
}

function stay() {}
