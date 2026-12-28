import styled from 'styled-components';

import { colors, krtekRadius } from '../../lib/foundations';
import { Row } from './Row';

// A group with the look of `Group` in `lib/krtek` for cells. It doesn't hide what goes outside of it,
// so that a row can open a menu.
export const PanelGroup = styled.div({
  '--cell-background': colors.panel,
  '--cell-hover': colors.menuPanel,

  display: 'flex',
  flexDirection: 'column',
  border: `1px solid ${colors.edge}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,

  '&:empty': {
    display: 'none',
  },

  '& > * + *': {
    borderTop: `1px solid ${colors.edge}`,
  },
  [`& ${Row}`]: {
    marginBottom: 0,
    paddingRight: '8px',
  },
  [`& > :first-child, & > :first-child ${Row}`]: {
    borderTopLeftRadius: '15px',
    borderTopRightRadius: '15px',
  },
  [`& > :last-child, & > :last-child ${Row}`]: {
    borderBottomLeftRadius: '15px',
    borderBottomRightRadius: '15px',
  },
});
