import React from 'react';
import styled from 'styled-components';

import { colors } from '../../lib/foundations';

const StyledFooter = styled.div({
  display: 'flex',
  flex: 'none',
  gap: '12px',
  margin: '0 var(--page-margin-right) 0 var(--page-margin-left)',
  padding: '12px 0',
  borderTop: `1px solid ${colors.edge}`,
  '& > *': {
    flex: '1 1 0',
  },
});

// The buttons of a page that is filled in and then saved. They stay at the bottom of the page while
// the rest of it scrolls, and share the width.
export function PageFooter({ children }: React.PropsWithChildren) {
  return <StyledFooter data-testid="page-footer">{children}</StyledFooter>;
}
