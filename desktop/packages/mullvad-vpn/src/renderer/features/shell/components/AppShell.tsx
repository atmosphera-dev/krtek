import React from 'react';
import styled from 'styled-components';

import { colors } from '../../../lib/foundations';
import { Hero } from '../../home';
import { MullvadActionProvider } from '../../home/MullvadActionContext';
import { shellColumns, shellVariables } from '../layout';
import { AccountPill } from './AccountPill';
import { BackOrWordmark } from './BackOrWordmark';
import { SettingsGear } from './SettingsGear';

const StyledShell = styled.div`
  ${shellVariables}

  display: grid;
  grid-template-columns: ${shellColumns};
  grid-template-rows: minmax(0, 1fr);
  justify-content: center;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background-color: ${colors.black};
`;

const StyledStatusColumn = styled.div({
  display: 'flex',
  flexDirection: 'column',
  minWidth: 0,
  minHeight: 0,
  padding: '0 var(--shell-side-padding)',
});

const StyledCorner = styled.div({
  display: 'flex',
  alignItems: 'center',
  flex: 'none',
  gap: 'var(--shell-gear-gap)',
  height: 'var(--shell-bottom-bar-height)',
});

const StyledPageColumn = styled.div({
  position: 'relative',
  minWidth: 0,
  minHeight: 0,
  // Only the page slides when another one opens, see `useViewTransitions`.
  viewTransitionName: 'page',
});

// The left column is the same on every screen and stays mounted. Pages open in the right one.
export function AppShell({ children }: React.PropsWithChildren) {
  return (
    <MullvadActionProvider>
      <StyledShell>
        <StyledStatusColumn data-testid="status-column">
          <BackOrWordmark />
          <Hero />
          <StyledCorner>
            <SettingsGear />
            <AccountPill />
          </StyledCorner>
        </StyledStatusColumn>
        <StyledPageColumn data-testid="page-column">{children}</StyledPageColumn>
      </StyledShell>
    </MullvadActionProvider>
  );
}
