import { useCallback, useRef } from 'react';
import { Route, Switch } from 'react-router';

import { RoutePath } from '../../shared/routes';
import { AppShell } from '../features/shell';
import { WireGuardProvider } from '../features/wireguard';
import { useViewTransitions } from '../lib/transition-hooks';
import {
  SetupFinished,
  TimeAdded,
  VoucherInput,
  VoucherVerificationSuccess,
} from './ExpiredAccountAddTime';
import Focus, { IFocusHandle } from './Focus';
import StateTriggeredNavigation from './StateTriggeredNavigation';
import {
  AccountDeletedView,
  AccountView,
  ActiveFeaturesView,
  AntiCensorshipView,
  ApiAccessView,
  AppInfoView,
  AppUpgradeView,
  AutoConnectView,
  ChangelogView,
  ConnectionDetailsView,
  DaitaSettingsView,
  DebugView,
  DeleteAccountConfirmationView,
  DeleteAccountView,
  DnsCheckView,
  EditApiAccessView,
  ExpiredAccountErrorView,
  FilterView,
  LaunchView,
  LocalNetworkRuleView,
  LocalNetworkSharingView,
  LoginView,
  LwoSettingsView,
  MainView,
  ManageDevicesView,
  MultihopSettingsView,
  PingView,
  PrivacyPolicyView,
  ProblemReportView,
  SelectLanguageView,
  SelectLocationView,
  SettingsImportView,
  SettingsTextImportView,
  SettingsView,
  ShadowsocksSettingsView,
  SplitDnsEditorView,
  SplitDnsView,
  SplitTunnelingView,
  SupportView,
  TooManyDevicesView,
  UdpOverTcpSettingsView,
  UserInterfaceSettingsView,
  VpnSettingsView,
  WireGuardAutoSwitchView,
  WireguardPortView,
  WireGuardRangesView,
  WireGuardSettingsView,
} from './views';

export default function AppRouter() {
  const focusRef = useRef<IFocusHandle>(null);
  const onNavigation = useCallback(() => {
    focusRef.current?.resetFocus();
  }, [focusRef]);

  const currentLocation = useViewTransitions(onNavigation);

  return (
    <WireGuardProvider>
      <StateTriggeredNavigation />
      <Focus ref={focusRef}>
        <AppShell>
          <Switch key={currentLocation.key} location={currentLocation}>
            <Route exact path={RoutePath.launch} component={LaunchView} />
            <Route exact path={RoutePath.login} component={LoginView} />
            <Route exact path={RoutePath.tooManyDevices} component={TooManyDevicesView} />
            <Route exact path={RoutePath.main} component={MainView} />
            <Route exact path={RoutePath.connectionDetails} component={ConnectionDetailsView} />
            <Route exact path={RoutePath.activeFeatures} component={ActiveFeaturesView} />
            <Route exact path={RoutePath.wireGuardSettings} component={WireGuardSettingsView} />
            <Route exact path={RoutePath.wireGuardRanges} component={WireGuardRangesView} />
            <Route exact path={RoutePath.wireGuardAutoSwitch} component={WireGuardAutoSwitchView} />
            <Route exact path={RoutePath.localNetworkSharing} component={LocalNetworkSharingView} />
            <Route exact path={RoutePath.localNetworkRule} component={LocalNetworkRuleView} />
            <Route exact path={RoutePath.splitDns} component={SplitDnsView} />
            <Route exact path={RoutePath.splitDnsEditor} component={SplitDnsEditorView} />
            <Route exact path={RoutePath.expired} component={ExpiredAccountErrorView} />
            <Route exact path={RoutePath.redeemVoucher} component={VoucherInput} />
            <Route exact path={RoutePath.voucherSuccess} component={VoucherVerificationSuccess} />
            <Route exact path={RoutePath.timeAdded} component={TimeAdded} />
            <Route exact path={RoutePath.setupFinished} component={SetupFinished} />
            <Route exact path={RoutePath.account} component={AccountView} />
            <Route exact path={RoutePath.deleteAccount} component={DeleteAccountView} />
            <Route
              exact
              path={RoutePath.deleteAccountConfirmation}
              component={DeleteAccountConfirmationView}
            />
            <Route exact path={RoutePath.accountDeleted} component={AccountDeletedView} />
            <Route exact path={RoutePath.settings} component={SettingsView} />
            <Route exact path={RoutePath.autoConnect} component={AutoConnectView} />
            <Route exact path={RoutePath.ping} component={PingView} />
            <Route exact path={RoutePath.dnsCheck} component={DnsCheckView} />
            <Route exact path={RoutePath.privacyPolicy} component={PrivacyPolicyView} />
            <Route exact path={RoutePath.selectLanguage} component={SelectLanguageView} />
            <Route
              exact
              path={RoutePath.userInterfaceSettings}
              component={UserInterfaceSettingsView}
            />
            <Route exact path={RoutePath.multihopSettings} component={MultihopSettingsView} />
            <Route exact path={RoutePath.vpnSettings} component={VpnSettingsView} />
            <Route exact path={RoutePath.daitaSettings} component={DaitaSettingsView} />
            <Route exact path={RoutePath.udpOverTcp} component={UdpOverTcpSettingsView} />
            <Route exact path={RoutePath.shadowsocks} component={ShadowsocksSettingsView} />
            <Route exact path={RoutePath.splitTunneling} component={SplitTunnelingView} />
            <Route exact path={RoutePath.apiAccessMethods} component={ApiAccessView} />
            <Route exact path={RoutePath.settingsImport} component={SettingsImportView} />
            <Route exact path={RoutePath.settingsTextImport} component={SettingsTextImportView} />
            <Route exact path={RoutePath.editApiAccessMethods} component={EditApiAccessView} />
            <Route exact path={RoutePath.support} component={SupportView} />
            <Route exact path={RoutePath.problemReport} component={ProblemReportView} />
            <Route exact path={RoutePath.debug} component={DebugView} />
            <Route exact path={RoutePath.selectLocation} component={SelectLocationView} />
            <Route exact path={RoutePath.filter} component={FilterView} />
            <Route exact path={RoutePath.appInfo} component={AppInfoView} />
            <Route exact path={RoutePath.changelog} component={ChangelogView} />
            <Route exact path={RoutePath.appUpgrade} component={AppUpgradeView} />
            <Route exact path={RoutePath.manageDevices} component={ManageDevicesView} />
            <Route exact path={RoutePath.antiCensorship} component={AntiCensorshipView} />
            <Route exact path={RoutePath.wireguardPort} component={WireguardPortView} />
            <Route exact path={RoutePath.lwo} component={LwoSettingsView} />
          </Switch>
        </AppShell>
      </Focus>
    </WireGuardProvider>
  );
}
