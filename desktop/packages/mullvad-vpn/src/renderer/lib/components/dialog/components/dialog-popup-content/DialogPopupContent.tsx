import styled from 'styled-components';

import { spacings } from '../../../../foundations';
import { Alert, type AlertProps } from '../../../alert';
import { StyledAlertIcon } from '../../../alert/components';
import { StyledButton } from '../../../button';

export type DialogPopupContentProps = AlertProps;

const StyledDialogContainer = styled(Alert)`
  > ${StyledAlertIcon}:first-child {
    margin-top: ${spacings.small};
  }

  flex: 1;
  min-width: 0;

  && {
    gap: 12px;
  }

  // The only button of a dialog, without a group.
  > ${StyledButton} {
    margin-top: 10px;
  }
`;
export function DialogPopupContent(props: DialogPopupContentProps) {
  return <StyledDialogContainer {...props} />;
}
