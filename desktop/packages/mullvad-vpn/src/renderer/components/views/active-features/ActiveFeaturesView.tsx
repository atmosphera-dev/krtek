import React from 'react';

import { FeatureIndicator } from '../../../../shared/daemon-rpc-types';
import { messages } from '../../../../shared/gettext';
import { useFeatureIndicators } from '../../../features/home';
import { FeatureRow, updateFeatureRows } from '../../../features/home/utils';
import { Page } from '../../../features/shell';
import { ActionRow, Group } from '../../../lib/krtek';
import { useSelector } from '../../../redux/store';

const noFeatures: FeatureIndicator[] = [];

export function ActiveFeaturesView() {
  const tunnelState = useSelector((state) => state.connection.status);
  const indicators = useFeatureIndicators();

  const features =
    ('featureIndicators' in tunnelState ? tunnelState.featureIndicators : undefined) ?? noFeatures;
  const rows = useFeatureRows(features);

  return (
    <Page title={messages.pgettext('connect-view', 'Active features')}>
      <Group>
        {rows.length === 0 && (
          <ActionRow title={messages.gettext('None')} disabled onClick={doNothing} />
        )}
        {rows.map(({ feature, active }) => (
          <ActionRow
            key={feature}
            title={indicators[feature].label}
            opensPage
            disabled={!active}
            onClick={indicators[feature].onClick ?? doNothing}
            data-testid="feature-indicator"
          />
        ))}
      </Group>
    </Page>
  );
}

function useFeatureRows(features: FeatureIndicator[]): FeatureRow[] {
  const [previousFeatures, setPreviousFeatures] = React.useState(features);
  const [rows, setRows] = React.useState(() => updateFeatureRows([], features));

  // Updated while rendering, so that the rows never show an older set.
  if (features !== previousFeatures) {
    setPreviousFeatures(features);
    setRows(updateFeatureRows(rows, features));
  }

  return rows;
}

function doNothing() {}
