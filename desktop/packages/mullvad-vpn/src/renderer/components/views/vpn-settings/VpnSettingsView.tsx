import { messages } from '../../../../shared/gettext';
import { AutoStartSetting } from '../../../features/client/components';
import { EnableIpv6Setting, QuantumResistantSetting } from '../../../features/tunnel/components';
import { FlexColumn } from '../../../lib/components/flex-column';
import { View } from '../../../lib/components/view';
import { useHistory } from '../../../lib/history';
import { AppNavigationHeader } from '../..';
import { BackAction } from '../../keyboard-navigation';
import { NavigationContainer } from '../../NavigationContainer';
import { NavigationScrollbars } from '../../NavigationScrollbars';
import { HeaderTitle } from '../../SettingsHeader';
import {
  AntiCensorshipListItem,
  CustomDnsSettings,
  DnsBlockerSettings,
  IpOverrideSettings,
  IpVersionSetting,
  KillSwitchSetting,
  MtuSetting,
} from './components';

// Auto-connect, Lockdown mode and local network sharing have pages of their own in Settings.
export function VpnSettingsView() {
  const { pop } = useHistory();

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={pop}>
        <NavigationContainer>
          <AppNavigationHeader
            title={
              // TRANSLATORS: Navigation button to the settings of the Mullvad connection
              messages.pgettext('settings-view', 'Mullvad settings')
            }
          />

          <NavigationScrollbars>
            <View.Content>
              <View.Container horizontalMargin="medium" gap="medium" flexDirection="column">
                <HeaderTitle>{messages.pgettext('settings-view', 'Mullvad settings')}</HeaderTitle>

                <FlexColumn gap="medium">
                  <AutoStartSetting />

                  <FlexColumn gap="medium">
                    <DnsBlockerSettings position="solo" />
                    <CustomDnsSettings position="solo" />
                  </FlexColumn>

                  <EnableIpv6Setting position="solo" />
                  <KillSwitchSetting position="solo" />
                  <AntiCensorshipListItem position="solo" />
                  <QuantumResistantSetting position="solo" />
                  <IpVersionSetting />
                  <MtuSetting />
                  <IpOverrideSettings position="solo" />
                </FlexColumn>
              </View.Container>
            </View.Content>
          </NavigationScrollbars>
        </NavigationContainer>
      </BackAction>
    </View>
  );
}
