import { messages } from '../../../../shared/gettext';
import { Button } from '../../../lib/components';
import { View } from '../../../lib/components/view';
import { useHistory } from '../../../lib/history';
import { AppNavigationHeader } from '../../app-navigation-header';
import { BackAction } from '../../keyboard-navigation';
import { NavigationContainer } from '../../NavigationContainer';
import { NavigationScrollbars } from '../../NavigationScrollbars';
import { PageFooter } from '../../page-footer';
import { OwnershipFilter, ProviderFilter } from './components';
import { FilterViewContextProvider, useFilterViewContext } from './FilterViewContext';
import { useHandleApplyFilter } from './hooks';

function FilterViewImpl() {
  const history = useHistory();
  const { availableProviders, selectedProviders } = useFilterViewContext();
  const handleApply = useHandleApplyFilter();

  const noSelectedProviders = availableProviders.every(
    (provider) => !selectedProviders.includes(provider),
  );

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={history.pop}>
        <NavigationContainer>
          <AppNavigationHeader
            title={
              // TRANSLATORS: Title label in navigation bar
              messages.pgettext('filter-nav', 'Filter')
            }
            titleVisible
          />
          <NavigationScrollbars fillContainer>
            <View.Content>
              <View.Container horizontalMargin="medium" flexDirection="column" gap="small">
                <OwnershipFilter defaultOpen />
                <ProviderFilter defaultOpen />
              </View.Container>
            </View.Content>
          </NavigationScrollbars>
          <PageFooter>
            <Button color="success" disabled={noSelectedProviders} onClick={handleApply}>
              <Button.Text>
                {noSelectedProviders
                  ? messages.gettext('No matching servers found')
                  : messages.gettext('Apply')}
              </Button.Text>
            </Button>
          </PageFooter>
        </NavigationContainer>
      </BackAction>
    </View>
  );
}

export function FilterView() {
  return (
    <FilterViewContextProvider>
      <FilterViewImpl />
    </FilterViewContextProvider>
  );
}
