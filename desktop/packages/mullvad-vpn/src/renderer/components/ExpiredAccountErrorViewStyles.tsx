import styled from 'styled-components';

import { colors, FontFamilies } from '../lib/foundations';
import AccountNumberLabel from './AccountNumberLabel';
import { tinyText } from './common-styles';
import CustomScrollbars from './CustomScrollbars';

export const StyledAccountNumberLabel = styled(AccountNumberLabel)({
  fontFamily: FontFamilies.openSans,
  lineHeight: '20px',
  fontSize: '20px',
  fontWeight: 700,
  color: colors.white,
});

export const StyledCustomScrollbars = styled(CustomScrollbars)({
  flex: 1,
});

export const StyledMessage = styled.span(tinyText, {
  marginBottom: '20px',
  color: colors.value,
});

export const StyledAccountNumberMessage = styled.span(tinyText, {
  color: colors.white,
});

export const StyledAccountNumberContainer = styled.div({
  display: 'flex',
  height: '50px',
  alignItems: 'center',
});

export const StyledDeviceLabel = styled.span(tinyText, {
  lineHeight: '20px',
  color: colors.white,
});
