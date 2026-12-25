import React from 'react';
import styled from 'styled-components';

import { Dialog } from '../components/dialog';
import { colors, krtekType } from '../foundations';
import { ActionButton, ActionButtonPair } from './ActionButton';

const StyledContent = styled.div({
  display: 'flex',
  flexDirection: 'column',
  width: '100%',
  minWidth: 0,
});

const StyledTitle = styled(Dialog.Title)(krtekType.pageTitle);

const StyledText = styled.p<{ $error: boolean }>(krtekType.body, (props) => ({
  marginTop: '12px',
  fontSize: '15px',
  lineHeight: '21px',
  color: props.$error ? colors.nosePink : colors.value,
  overflowWrap: 'anywhere',
}));

const StyledButtons = styled(ActionButtonPair)({
  marginTop: '22px',
});

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  text?: string;
  /** Takes the place of `text`, so that the buttons stay under the mouse. */
  errorText?: string;
  cancelText: string;
  confirmText: string;
  destructive?: boolean;
  /** Also for Escape and a click outside. */
  onCancel: () => void;
  onConfirm: () => void;
}

// A question over the whole window. The button that changes nothing is on the left.
export function ConfirmDialog({
  open,
  title,
  text,
  errorText,
  cancelText,
  confirmText,
  destructive = false,
  onCancel,
  onConfirm,
}: ConfirmDialogProps) {
  const shownText = errorText ?? text;

  return (
    <Dialog open={open} onOpenChange={onCancel}>
      <Dialog.Portal>
        <Dialog.Popup>
          <StyledContent>
            <StyledTitle>{title}</StyledTitle>
            {shownText && (
              <StyledText
                $error={errorText !== undefined}
                role={errorText === undefined ? undefined : 'alert'}>
                {shownText}
              </StyledText>
            )}
            <StyledButtons>
              <ActionButton $variant="cancel" onClick={onCancel}>
                {cancelText}
              </ActionButton>
              <ActionButton $variant={destructive ? 'destructive' : 'main'} onClick={onConfirm}>
                {confirmText}
              </ActionButton>
            </StyledButtons>
          </StyledContent>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog>
  );
}
