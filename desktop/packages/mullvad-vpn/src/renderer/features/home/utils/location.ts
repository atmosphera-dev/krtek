import { sprintf } from 'sprintf-js';

import { ICustomList } from '../../../../shared/daemon-rpc-types';
import { messages, relayLocations } from '../../../../shared/gettext';
import { IRelayLocationCountryRedux, RelaySettingsRedux } from '../../../redux/settings/reducers';

// Where the internet sees this computer, for example "Canada, Vancouver".
export function getInternetLocation(country?: string, city?: string): string {
  return [country, city]
    .filter((name) => name !== undefined && name !== '')
    .map((name) => relayLocations.gettext(name!))
    .join(', ');
}

// The location that the user has selected.
export function getSelectedLocationName(
  relaySettings: RelaySettingsRedux,
  customLists: ICustomList[],
  countries: IRelayLocationCountryRedux[],
): string {
  if (!('normal' in relaySettings)) {
    return 'Custom';
  }

  const location = relaySettings.normal.location;
  if (location === 'any') {
    return 'Automatic';
  } else if ('customList' in location) {
    return customLists.find(({ id }) => id === location.customList)?.name ?? 'Unknown';
  }

  const country = countries.find(({ code }) => code === location.country);
  if ('hostname' in location || 'city' in location) {
    const city = country?.cities.find(({ code }) => code === location.city);
    if (!city) {
      return 'Unknown';
    }

    const cityName = relayLocations.gettext(city.name);
    if (!('hostname' in location)) {
      return cityName;
    }
    return sprintf(
      // TRANSLATORS: The selected location label displayed on the main view, when a user selected a specific host to connect to.
      // TRANSLATORS: Example: Malmö (se-mma-001)
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(city)s - a city name
      // TRANSLATORS: %(hostname)s - a hostname
      messages.pgettext('connect-container', '%(city)s (%(hostname)s)'),
      { city: cityName, hostname: location.hostname },
    );
  }

  return country ? relayLocations.gettext(country.name) : 'Unknown';
}
