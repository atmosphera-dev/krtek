import React from 'react';

import { urls } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { useAppContext } from '../../../context';
import { useHistory } from '../../../lib/history';
import { ActionRow, Group, LinkRow, Section, SectionHeading } from '../../../lib/krtek';
import { useVersionCurrent, useVersionSuggestedUpgrade } from '../../../redux/hooks';
import { useSettingsGroups } from '../hooks';
import {
  getSettingsHeading,
  getSettingsTitle,
  getSettingsValueText,
  settingsIcons,
  SettingsRow,
} from '../utils';

export function SettingsGroups() {
  return useSettingsGroups().map(({ id, rows }) => {
    const heading = getSettingsHeading(id);

    return (
      <Section key={id} data-testid={`settings-group-${id}`}>
        {heading && <SectionHeading>{heading}</SectionHeading>}
        <Group>
          {rows.map((row) => (
            <SettingsGroupRow key={row.id} row={row} />
          ))}
        </Group>
      </Section>
    );
  });
}

function SettingsGroupRow({ row }: { row: SettingsRow }) {
  const { id, target, value, disabled } = row;
  const history = useHistory();
  const { openUrl } = useAppContext();
  const appVersion = useAppVersionText();

  const open = React.useCallback(() => {
    if (target.type === 'page') {
      history.push(target.route);
    } else {
      void openUrl(urls[target.url]);
    }
  }, [target, history, openUrl]);

  const props = {
    icon: settingsIcons[id],
    title: getSettingsTitle(id),
    onClick: open,
    'data-testid': `settings-row-${id}`,
  };

  return target.type === 'link' ? (
    <LinkRow {...props} />
  ) : (
    <ActionRow
      {...props}
      subtitle={id === 'app-info' ? appVersion : undefined}
      value={value && getSettingsValueText(value)}
      disabled={disabled}
      opensPage
    />
  );
}

function useAppVersionText(): string {
  const { current } = useVersionCurrent();
  const { suggestedUpgrade } = useVersionSuggestedUpgrade();

  return suggestedUpgrade
    ? // TRANSLATORS: Label for the app info list item indicating that an update is available and can be downloaded
      messages.pgettext('settings-view', 'Update available')
    : current.gui;
}
