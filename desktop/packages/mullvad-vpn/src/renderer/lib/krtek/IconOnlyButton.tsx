import React from 'react';
import styled from 'styled-components';

import { colors } from '../foundations';
import { MaterialIcon, MaterialIconName } from './MaterialIcon';

const StyledButton = styled.button({
  position: 'relative',
  flex: 'none',
  borderRadius: '50%',
  color: colors.ink,
  // Larger to click on than it looks.
  '&::after': {
    content: '""',
    position: 'absolute',
    inset: '-8px',
  },
  '&:not(:disabled):hover': {
    color: colors.hatYellow,
  },
  '&:disabled': {
    opacity: 0.36,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '2px',
  },
});

export interface IconOnlyButtonProps
  extends Omit<React.ComponentPropsWithRef<'button'>, 'children' | 'aria-label'>,
    Required<Pick<React.AriaAttributes, 'aria-label'>> {
  icon: MaterialIconName;
}

export function IconOnlyButton({ icon, ...props }: IconOnlyButtonProps) {
  return (
    <StyledButton type="button" {...props}>
      <MaterialIcon name={icon} />
    </StyledButton>
  );
}
