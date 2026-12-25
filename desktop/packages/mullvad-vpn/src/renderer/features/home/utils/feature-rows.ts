import { FeatureIndicator } from '../../../../shared/daemon-rpc-types';

export interface FeatureRow {
  feature: FeatureIndicator;
  active: boolean;
}

export function sortFeatures(features: readonly FeatureIndicator[]): FeatureIndicator[] {
  // The order of the enum is the order of priority.
  return [...features].sort((a, b) => a - b);
}

// The rows of an open Active features page. The set can change while the page is open, for example
// when Mullvad disconnects or tries another way in. Rows then stay where they are and only become
// inactive, and new ones are added at the end.
export function updateFeatureRows(
  rows: readonly FeatureRow[],
  features: readonly FeatureIndicator[],
): FeatureRow[] {
  const kept = rows.map(({ feature }) => ({ feature, active: features.includes(feature) }));
  const added = sortFeatures(features)
    .filter((feature) => !rows.some((row) => row.feature === feature))
    .map((feature) => ({ feature, active: true }));

  return [...kept, ...added];
}
