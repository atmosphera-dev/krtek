import { messages } from '../../../../shared/gettext';
import { Flex, TitleLarge } from '../../../lib/components';
import { View } from '../../../lib/components/view';
import { useHistory } from '../../../lib/history';
import { useVersionCurrent } from '../../../redux/hooks';
import { AppNavigationHeader } from '../../';
import { ChangelogList } from '../../changelog-list';
import { BackAction } from '../../keyboard-navigation';
import { NavigationContainer } from '../../NavigationContainer';
import { NavigationScrollbars } from '../../NavigationScrollbars';
import { HeaderTitle } from '../../SettingsHeader';
import { NoChangelogUpdates } from './components';
import { useChangelog, useShowChangelogList } from './hooks';

export const ChangelogView = () => {
  const { pop } = useHistory();
  const { current } = useVersionCurrent();
  const changelog = useChangelog();
  const showChangelogList = useShowChangelogList();

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={pop}>
        <NavigationContainer>
          <AppNavigationHeader
            title={
              // TRANSLATORS: Heading for the view of the changes and updates in the
              // TRANSLATORS: current version compared to the old version.
              messages.pgettext('changelog-view', 'What’s new')
            }
          />

          <NavigationScrollbars>
            <View.Content>
              <View.Container horizontalMargin="medium">
                <HeaderTitle>
                  {
                    // TRANSLATORS: Heading for the view of the changes and updates in the
                    // TRANSLATORS: current version compared to the old version.
                    messages.pgettext('changelog-view', 'What’s new')
                  }
                </HeaderTitle>
              </View.Container>
              <Flex flexDirection="column" gap="small">
                <View.Container horizontalMargin="medium">
                  <TitleLarge as="h2">{current}</TitleLarge>
                </View.Container>
                <View.Container horizontalMargin="medium" flexDirection="column">
                  {showChangelogList ? (
                    <ChangelogList changelog={changelog} />
                  ) : (
                    <NoChangelogUpdates />
                  )}
                </View.Container>
              </Flex>
            </View.Content>
          </NavigationScrollbars>
        </NavigationContainer>
      </BackAction>
    </View>
  );
};
