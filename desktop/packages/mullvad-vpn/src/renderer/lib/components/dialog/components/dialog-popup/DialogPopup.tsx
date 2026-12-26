import React from 'react';
import styled from 'styled-components';

import { colors, Radius, spacings } from '../../../../foundations';
import { Popup } from '../../../popup';
import { useDialogContext } from '../../DialogContext';

export type DialogPopupProps = React.ComponentPropsWithoutRef<'dialog'>;

export const StyledDialogPopup = styled(Popup)`
  --transition-duration: 0.25s;
  --initial-opacity: 0;
  --initial-scale: 0.9;

  display: none;
  top: 50%;
  left: 50%;
  translate: -50% -50%;

  padding: 22px 24px 24px;
  background-color: ${colors.edge};
  border: 1px solid ${colors.menuEdge};
  border-radius: ${Radius.radius16};

  // The dialog has the color that buttons and rows have elsewhere, so they are lighter in here.
  --color-blue: ${colors.whiteOnBlue10};
  --color-blue60: ${colors.whiteOnBlue20};
  --color-blue40: ${colors.whiteOnBlue5};

  opacity: var(--initial-opacity);
  scale: var(--initial-scale);
  transform-origin: center center;

  width: min(400px, calc(100vw - (${spacings.medium} * 2)));
  max-height: calc(100vh - (${spacings.medium} * 2));

  transition-property: opacity, scale, display, overlay;
  transition-duration: var(--transition-duration);
  transition-behavior: allow-discrete;

  &&[open] {
    display: flex;
    opacity: 1;
    scale: 1;

    @starting-style {
      opacity: var(--initial-opacity);
      scale: var(--initial-scale);
    }
  }

  &&::backdrop {
    background: ${colors.scrim};
    opacity: var(--initial-opacity);

    transition-property: opacity;
    transition-duration: var(--transition-duration);
  }

  &&[open]::backdrop {
    opacity: 1;
  }

  // Set starting styles here since psuedo-elements cannot contain nested rules
  @starting-style {
    &&[open]::backdrop {
      opacity: var(--initial-opacity);
    }
  }
`;

export function DialogPopup({ children, ...props }: DialogPopupProps) {
  const { titleId, open, onOpenChange } = useDialogContext();

  return (
    <StyledDialogPopup
      open={open}
      onOpenChange={onOpenChange}
      aria-modal="true"
      aria-labelledby={titleId}
      {...props}>
      {children}
    </StyledDialogPopup>
  );
}
