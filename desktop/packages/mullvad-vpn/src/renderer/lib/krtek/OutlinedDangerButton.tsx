import React from 'react';
import styled from 'styled-components';

import { colors } from '../foundations';
import { ActionButton } from './ActionButton';

const StyledButton = styled(ActionButton)({
  borderColor: colors.nosePink,
  color: colors.nosePink,
});

// Ends something, but nothing gets lost: log out and quit.
export function OutlinedDangerButton(props: React.ComponentPropsWithRef<'button'>) {
  return <StyledButton $variant="cancel" {...props} />;
}
