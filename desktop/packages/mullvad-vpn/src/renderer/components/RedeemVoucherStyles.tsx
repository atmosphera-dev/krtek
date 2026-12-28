import styled from 'styled-components';

import { colors } from '../lib/foundations';
import { normalText } from './common-styles';
import FormattableTextInput from './FormattableTextInput';

export const StyledInput = styled(FormattableTextInput)(normalText, {
  flex: 1,
  overflow: 'hidden',
  padding: '14px',
  fontWeight: 600,
  lineHeight: '26px',
  color: colors.white,
  backgroundColor: colors.panel,
  border: `1px solid ${colors.controlOutline}`,
  borderRadius: '16px',
  '&&:focus': {
    outline: `2px solid ${colors.hatYellow}`,
    outlineOffset: '-2px',
  },
  '&&::placeholder': {
    color: colors.whiteOnBlue60,
  },
});

export const StyledEmptyResponse = styled.span({
  height: '18px',
});
