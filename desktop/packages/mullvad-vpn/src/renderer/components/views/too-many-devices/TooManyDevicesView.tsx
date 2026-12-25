import { useCallback } from 'react';
import styled from 'styled-components';

import { IDevice } from '../../../../shared/daemon-rpc-types';
import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { useAppContext } from '../../../context';
import { Button, Text } from '../../../lib/components';
import { View } from '../../../lib/components/view';
import { TransitionType, useHistory } from '../../../lib/history';
import { useSelector } from '../../../redux/store';
import { AppNavigationHeader } from '../../app-navigation-header';
import CustomScrollbars from '../../CustomScrollbars';
import { DeviceList } from '../../device-list';
import { BackAction } from '../../keyboard-navigation';
import { PageFooter } from '../../page-footer';
import { SteadyText } from '../../steady-text';

const StyledCustomScrollbars = styled(CustomScrollbars)({
  flex: 1,
});

export function TooManyDevicesView() {
  const { reset } = useHistory();
  const { login, cancelLogin } = useAppContext();
  const accountNumber = useSelector((state) => state.account.accountNumber)!;
  const devices = useSelector((state) => state.account.devices);
  const loginState = useSelector((state) => state.account.status);

  const continueLogin = useCallback(() => {
    void login(accountNumber);
    reset(RoutePath.login, { transition: TransitionType.pop });
  }, [reset, login, accountNumber]);

  const cancel = useCallback(() => {
    cancelLogin();
    reset(RoutePath.login, { transition: TransitionType.pop });
  }, [reset, cancelLogin]);

  const continueButtonDisabled = devices.length === 5 || loginState.type !== 'too many devices';

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={cancel}>
        <AppNavigationHeader title={getTitle(devices)} aria-live="polite" />
        <StyledCustomScrollbars fillContainer>
          <View.Content>
            {devices !== undefined && (
              <View.Container
                flexDirection="column"
                horizontalMargin="medium"
                gap="medium"
                padding={{ top: 'tiny' }}>
                <Text variant="labelTiny" color="whiteAlpha60">
                  <SteadyText shown={devices.length === 5 ? 0 : 1} texts={getSubtitles()} />
                </Text>
                <DeviceList devices={devices} />
              </View.Container>
            )}
          </View.Content>
        </StyledCustomScrollbars>
        {devices !== undefined && (
          <PageFooter>
            <Button variant="secondary" onClick={cancel}>
              <Button.Text>{messages.gettext('Back')}</Button.Text>
            </Button>
            <Button color="success" onClick={continueLogin} disabled={continueButtonDisabled}>
              <Button.Text>
                {
                  // TRANSLATORS: Button for continuing login process.
                  messages.pgettext('device-management', 'Continue with login')
                }
              </Button.Text>
            </Button>
          </PageFooter>
        )}
      </BackAction>
    </View>
  );
}

function getTitle(devices: Array<IDevice>): string {
  if (devices.length === 5) {
    // TRANSLATORS: Page title informing user that the login failed due to too many registered
    // TRANSLATORS: devices on account.
    return messages.pgettext('device-management', 'Too many devices');
  } else {
    // TRANSLATORS: Page title informing user that enough devices has been removed to continue
    // TRANSLATORS: login process.
    return messages.pgettext('device-management', 'Super!');
  }
}

// The list of devices is below this text, and stays in place when one of them is removed.
function getSubtitles(): Array<string> {
  return [
    messages.pgettext(
      'device-management',
      'Please log out of at least one by removing it from the list below. You can find the corresponding device name under the device’s Account settings.',
    ),
    messages.pgettext('device-management', 'You can now continue logging in on this device.'),
  ];
}
