import styled from 'styled-components';

import { colors, krtekType } from '../foundations';

export const TextButton = styled.button(krtekType.noticeTitle, {
  flex: 'none',
  alignSelf: 'flex-start',
  color: colors.hatYellow,
  borderRadius: '4px',
  '&:hover': {
    color: colors.ink,
  },
  '&:disabled': {
    opacity: 0.36,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '2px',
  },
});
