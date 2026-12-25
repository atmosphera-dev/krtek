import styled from 'styled-components';

import { colors } from '../foundations';
import { ActionButton } from './ActionButton';

// Ends something, but nothing gets lost: log out and quit.
export const OutlinedDangerButton = styled(ActionButton).attrs({ $variant: 'cancel' })({
  borderColor: colors.nosePink,
  color: colors.nosePink,
});
