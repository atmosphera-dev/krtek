import React from 'react';
import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';
import log from '../../../../shared/logging';
import { RoutePath } from '../../../../shared/routes';
import { useAppContext } from '../../../context';
import { useHistory } from '../../../lib/history';
import { ActionRow, Group, SwitchRow } from '../../../lib/krtek';
import { useSelector } from '../../../redux/store';
import { useFeatureIndicators, useHomeState } from '../hooks';
import {
  getHostnameText,
  getInternetLocation,
  getLocationRowKind,
  getMullvadRowColor,
  getMullvadRowLabel,
  getMullvadRowStatus,
  getMullvadSwitch,
  getSelectedLocationName,
  hasLiveConnection,
  isLocationRowEnabled,
  mullvadName,
  sortFeatures,
} from '../utils';

// Always the same five rows. What doesn't apply is dimmed.
export function MullvadGroup() {
  const { mullvad } = useHomeState();
  const live = hasLiveConnection(mullvad);

  return (
    <Group aria-label={mullvadName} data-testid="mullvad-group">
      <MullvadSwitchRow />
      <LocationRow />
      <ReconnectRow disabled={!live} />
      <ActiveFeaturesRow disabled={!live} />
      <ConnectionDetailsRow disabled={!live} />
    </Group>
  );
}

function useOpenRoute(route: RoutePath) {
  const history = useHistory();
  return React.useCallback(() => history.push(route), [history, route]);
}

function MullvadSwitchRow() {
  const { mullvad, access } = useHomeState();
  const { connectTunnel, disconnectTunnel } = useAppContext();
  const { checked, action } = getMullvadSwitch(mullvad, access);
  const status = getMullvadRowStatus(mullvad, access);

  const toggle = React.useCallback(async () => {
    try {
      if (action === 'connect') {
        await connectTunnel();
      } else {
        await disconnectTunnel('gui-disconnect-button');
      }
    } catch (e) {
      const error = e as Error;
      log.error(`Failed to ${action} the tunnel: ${error.message}`);
    }
  }, [action, connectTunnel, disconnectTunnel]);

  return (
    <SwitchRow
      icon="security"
      title={mullvadName}
      subtitle={getMullvadRowLabel(status)}
      subtitleColor={getMullvadRowColor(status)}
      checked={checked}
      disabled={action === undefined}
      onToggle={toggle}
      data-testid="mullvad-switch"
    />
  );
}

function LocationRow() {
  const { mullvad, access } = useHomeState();
  const { country, city, hostname, entryHostname } = useSelector((state) => state.connection);
  const selectedLocation = useSelector((state) =>
    getSelectedLocationName(
      state.settings.relaySettings,
      state.settings.customLists,
      state.settings.relayLocations,
    ),
  );
  const openLogin = useOpenRoute(RoutePath.login);
  const openSelectLocation = useOpenRoute(RoutePath.selectLocation);

  if (getLocationRowKind(access) === 'log-in') {
    return (
      <ActionRow
        icon="account-circle"
        title={messages.gettext('Log in')}
        opensPage
        onClick={openLogin}
        data-testid="login-row"
      />
    );
  }

  const liveLocation = hasLiveConnection(mullvad) ? getInternetLocation(country, city) : '';

  return (
    <ActionRow
      icon="place"
      // TRANSLATORS: The row on the main screen that opens the list of Mullvad's locations.
      title={liveLocation || messages.pgettext('home-view', 'Location')}
      subtitle={liveLocation ? getHostnameText(hostname, entryHostname) : undefined}
      value={liveLocation ? undefined : selectedLocation}
      aria-label={sprintf(
        messages.pgettext('accessibility', 'Select location. Current location is %(location)s'),
        { location: liveLocation || selectedLocation },
      )}
      opensPage
      disabled={!isLocationRowEnabled(access)}
      onClick={openSelectLocation}
      data-testid="location-row"
    />
  );
}

interface LiveRowProps {
  disabled: boolean;
}

function ReconnectRow({ disabled }: LiveRowProps) {
  const { reconnectTunnel } = useAppContext();

  const reconnect = React.useCallback(async () => {
    try {
      await reconnectTunnel();
    } catch (e) {
      const error = e as Error;
      log.error(`Failed to reconnect the tunnel: ${error.message}`);
    }
  }, [reconnectTunnel]);

  return (
    <ActionRow
      icon="refresh"
      title={messages.gettext('Reconnect')}
      disabled={disabled}
      onClick={reconnect}
      data-testid="reconnect-row"
    />
  );
}

function ActiveFeaturesRow({ disabled }: LiveRowProps) {
  const tunnelState = useSelector((state) => state.connection.status);
  const indicators = useFeatureIndicators();
  const open = useOpenRoute(RoutePath.activeFeatures);

  const features = 'featureIndicators' in tunnelState ? (tunnelState.featureIndicators ?? []) : [];
  const value = sortFeatures(features)
    .map((feature) => indicators[feature].label)
    .join(', ');

  return (
    <ActionRow
      icon="auto-awesome"
      title={messages.pgettext('connect-view', 'Active features')}
      value={disabled ? undefined : value || messages.gettext('None')}
      opensPage
      disabled={disabled}
      onClick={open}
      data-testid="active-features-row"
    />
  );
}

function ConnectionDetailsRow({ disabled }: LiveRowProps) {
  const open = useOpenRoute(RoutePath.connectionDetails);

  return (
    <ActionRow
      icon="info"
      title={messages.pgettext('connect-view', 'Connection details')}
      opensPage
      disabled={disabled}
      onClick={open}
      data-testid="connection-details-row"
    />
  );
}
