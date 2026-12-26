import styled from 'styled-components';

import { colors, spacings } from '../lib/foundations';
import { smallText } from './common-styles';

export const StyledForm = styled.div({
  display: 'flex',
  flex: 1,
  flexDirection: 'column',
  margin: `0 ${spacings.small}`,
});

export const StyledFormMessageRow = styled.div({
  display: 'flex',
  flex: 1,
});

export const StyledMessageInput = styled.textarea(smallText, {
  flex: 1,
  borderRadius: '4px',
  padding: '14px',
  color: colors.blue,
  backgroundColor: colors.white,
  border: 'none',
  resize: 'none',
  fontWeight: 400,
});
