import React from 'react';
import styled from 'styled-components';

import { colors } from '../../lib/foundations';
import { Note } from '../../lib/krtek';
import { SteadyText } from '../steady-text';

const StyledFooter = styled.div({
  display: 'flex',
  flexDirection: 'column',
  flex: 'none',
  gap: '8px',
  margin: '0 var(--page-margin-right) 0 var(--page-margin-left)',
  padding: '12px 0',
  borderTop: `1px solid ${colors.edge}`,
});

const StyledButtons = styled.div({
  display: 'grid',
  gridAutoFlow: 'column',
  gridAutoColumns: 'minmax(0, 1fr)',
  gap: '12px',
});

interface PageFooterProps {
  // Everything that can be wrong with the page. There is always room for the longest of them.
  errorTexts?: string[];
  // The one of them that is shown above the buttons.
  errorText?: string;
}

// The buttons of a page that is filled in and then saved. They stay at the bottom of the page while
// the rest of it scrolls, and share the width.
export function PageFooter({
  errorTexts,
  errorText,
  children,
}: React.PropsWithChildren<PageFooterProps>) {
  return (
    <StyledFooter data-testid="page-footer">
      {errorTexts && (
        <Note $color="nosePink" role="alert">
          <SteadyText
            texts={errorTexts}
            shown={errorText === undefined ? -1 : errorTexts.indexOf(errorText)}
          />
        </Note>
      )}
      <StyledButtons>{children}</StyledButtons>
    </StyledFooter>
  );
}
