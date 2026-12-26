import { useCallback } from 'react';
import { sprintf } from 'sprintf-js';

import { type ISplitTunnelingApplication } from '../../../../../../../../../../shared/application-types';
import { messages } from '../../../../../../../../../../shared/gettext';
import { formatHtml } from '../../../../../../../../../lib/html-formatter';
import { Section, SectionTitle } from '../../../../../../../../cell';
import { ApplicationList } from '../../../../../application-list';
import { ApplicationRow } from '../../../../../application-row';
import { useFilteredSplitApplications } from '../../../../hooks';
import { useSplitTunnelingSettingsContext } from '../../../../SplitTunnelingSettingsContext';
import { useRemoveApplication } from './hooks';

export function SplitApplicationSection() {
  const filteredSplitApplications = useFilteredSplitApplications();
  const removeApplication = useRemoveApplication();
  const { searchTerm } = useSplitTunnelingSettingsContext();

  const excludedRowRenderer = useCallback(
    (application: ISplitTunnelingApplication) => (
      <ApplicationRow application={application} onRemove={removeApplication} />
    ),
    [removeApplication],
  );

  const emptyText =
    searchTerm === ''
      ? messages.gettext('None')
      : formatHtml(
          sprintf(messages.gettext('No result for <b>%(searchTerm)s</b>.'), { searchTerm }),
        );

  const sectionTitle = (
    <SectionTitle>{messages.pgettext('split-tunneling-view', 'Excluded apps')}</SectionTitle>
  );

  return (
    <Section sectionTitle={sectionTitle}>
      <ApplicationList
        data-testid="split-applications"
        applications={filteredSplitApplications}
        rowRenderer={excludedRowRenderer}
        emptyText={emptyText}
      />
    </Section>
  );
}
