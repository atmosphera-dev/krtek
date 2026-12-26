import styled from 'styled-components';

import { colors, krtekType } from '../../../lib/foundations';

export const StyledDeleteText = styled.div(krtekType.body, {
  display: 'flex',
  flexDirection: 'column',
  gap: '4px',
  padding: '0 4px',
  color: colors.ink,
  '& ul': {
    paddingLeft: '20px',
    listStyle: 'disc',
  },
});
