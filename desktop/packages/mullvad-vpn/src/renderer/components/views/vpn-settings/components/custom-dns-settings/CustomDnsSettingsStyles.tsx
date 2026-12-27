import styled from 'styled-components';

import { colors, FontFamilies } from '../../../../../lib/foundations';
import * as Cell from '../../../../cell';

export const StyledCustomDnsFooter = styled(Cell.CellFooter)({
  marginBottom: '2px',
});

export const StyledAddCustomDnsLabel = styled(Cell.Label)<{ $paddingLeft?: number }>((props) => ({
  fontFamily: FontFamilies.openSans,
  fontWeight: 400,
  fontSize: '16px',
  paddingLeft: (props.$paddingLeft ?? 32) + 'px',
  whiteSpace: 'pre-wrap',
  overflowWrap: 'break-word',
  width: '171px',
  marginRight: '25px',
}));

export const StyledItemContainer = styled(Cell.Container)({
  display: 'flex',
  paddingRight: '8px',
  backgroundColor: colors.blue,
  '&&:hover': {
    backgroundColor: colors.blue80,
  },
});

export const AddServerContainer = styled(Cell.Container)({
  display: 'flex',
  marginBottom: 0,
  paddingRight: '8px',
  borderRadius: '0 0 16px 16px',
  backgroundColor: colors.blue,
  '&&:hover': {
    backgroundColor: colors.blue80,
  },
});

export const StyledButton = styled.button({
  display: 'flex',
  alignItems: 'center',
  flex: 1,
  border: 'none',
  background: colors.transparent,
  padding: 0,
  margin: 0,
});

export const StyledLabel = styled(Cell.Label)({
  fontFamily: FontFamilies.openSans,
  fontWeight: 400,
  fontSize: '16px',
  paddingLeft: '32px',
  whiteSpace: 'pre-wrap',
  overflowWrap: 'break-word',
  width: '171px',
  marginRight: '25px',
});

export const StyledRemoveButton = styled.button({
  background: colors.transparent,
  border: 'none',
  padding: 0,
});
