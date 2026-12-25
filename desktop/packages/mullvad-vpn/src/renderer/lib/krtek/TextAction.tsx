import React from 'react';
import styled from 'styled-components';

import { colors, krtekType } from '../foundations';
import { MaterialIcon, MaterialIconName } from './MaterialIcon';

const StyledTextAction = styled.button(krtekType.title, {
  display: 'inline-flex',
  alignItems: 'center',
  alignSelf: 'flex-start',
  flex: 'none',
  gap: '8px',
  minHeight: '36px',
  padding: '0 12px',
  borderRadius: '18px',
  color: colors.hatYellow,
  textAlign: 'left',
  '&:not(:disabled):hover': {
    backgroundColor: colors.menuPanel,
  },
  '&:disabled': {
    opacity: 0.36,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '-2px',
  },
});

export interface TextActionProps extends React.ComponentPropsWithRef<'button'> {
  icon?: MaterialIconName;
}

// Android's text button. The smaller `TextButton` is for notices.
export function TextAction({ icon, children, ...props }: TextActionProps) {
  return (
    <StyledTextAction type="button" {...props}>
      {icon && <MaterialIcon name={icon} />}
      {children}
    </StyledTextAction>
  );
}
