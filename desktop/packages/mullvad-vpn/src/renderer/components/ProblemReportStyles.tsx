import styled from 'styled-components';

import { colors } from '../lib/foundations';
import { smallText } from './common-styles';

export const StyledForm = styled.div({
  display: 'flex',
  flex: 1,
  flexDirection: 'column',
});

export const StyledFormMessageRow = styled.div({
  display: 'flex',
  flex: 1,
});

export const StyledMessageInput = styled.textarea(smallText, {
  flex: 1,
  borderRadius: '16px',
  padding: '14px 16px',
  color: colors.white,
  backgroundColor: colors.panel,
  border: `1px solid ${colors.edge}`,
  '&&:focus': {
    outline: `2px solid ${colors.hatYellow}`,
    outlineOffset: '-2px',
  },
  '&&::placeholder': {
    color: colors.whiteAlpha60,
  },
  resize: 'none',
  fontWeight: 400,
});
