import React from 'react';
import styled from 'styled-components';

import { AppNavigationHeader } from '../../../components';
import { BackAction } from '../../../components/keyboard-navigation';
import { SettingsNavigationScrollbars } from '../../../components/Layout';
import { NavigationContainer } from '../../../components/NavigationContainer';
import { usePopOrMain } from '../../../history/hooks';
import { View } from '../../../lib/components/view';

const StyledBody = styled.main({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  gap: '16px',
  padding: '4px var(--page-margin-right) 16px var(--page-margin-left)',
});

interface PageProps {
  title: string;
  // At the right end of the title bar.
  actions?: React.ReactNode;
  children: React.ReactNode;
}

// A page in the right column: a title that stays, and a body that scrolls.
export function Page({ title, actions, children }: PageProps) {
  const back = usePopOrMain();

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={back}>
        <NavigationContainer>
          <AppNavigationHeader title={title}>{actions}</AppNavigationHeader>
          <SettingsNavigationScrollbars fillContainer>
            <StyledBody>{children}</StyledBody>
          </SettingsNavigationScrollbars>
        </NavigationContainer>
      </BackAction>
    </View>
  );
}
