import styled from 'styled-components';

import { colors, krtekRadius } from '../foundations';

// A panel of rows with a hairline between them.
export const Group = styled.section({
  flex: 'none',
  overflow: 'hidden',
  border: `1px solid ${colors.edge}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
  '& > * + *': {
    borderTop: `1px solid ${colors.edge}`,
  },
});
