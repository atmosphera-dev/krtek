import styled from 'styled-components';

import { MullvadGroup, WireGuardGroup } from '../../../features/home';
import { View } from '../../../lib/components/view';

const StyledScrollable = styled.main({
  height: '100%',
  overflowY: 'auto',
});

const StyledGroups = styled.div({
  display: 'flex',
  flexDirection: 'column',
  justifyContent: 'center',
  gap: '16px',
  minHeight: '100%',
  padding: 'var(--shell-main-padding)',
});

export function MainView() {
  return (
    <View backgroundColor="darkBlue">
      <StyledScrollable>
        <StyledGroups>
          <MullvadGroup />
          <WireGuardGroup />
        </StyledGroups>
      </StyledScrollable>
    </View>
  );
}
