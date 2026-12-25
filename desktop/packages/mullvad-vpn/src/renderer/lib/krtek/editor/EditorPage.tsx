import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { AppNavigationHeader } from '../../../components';
import { BackAction } from '../../../components/keyboard-navigation';
import { SettingsNavigationScrollbars } from '../../../components/Layout';
import { NavigationContainer } from '../../../components/NavigationContainer';
import { usePopOrMain } from '../../../history/hooks';
import { View } from '../../components/view';
import { colors } from '../../foundations';
import { ActionButton, ActionButtonPair } from '../ActionButton';
import { ConfirmDialog } from '../ConfirmDialog';
import { leaveGuard } from '../leave-guard';
import { Note } from '../Texts';
import { useLeaveQuestion } from './use-leave-question';

const StyledBody = styled.main({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  gap: '16px',
  padding: '4px var(--page-margin-right) 16px var(--page-margin-left)',
});

const StyledFooter = styled.footer({
  display: 'flex',
  flexDirection: 'column',
  flex: 'none',
  gap: '8px',
  margin: '0 var(--page-margin-right) 0 var(--page-margin-left)',
  padding: '12px 0',
  borderTop: `1px solid ${colors.edge}`,
});

export interface EditorPageProps {
  title: string;
  /** Whether there is something to lose. */
  dirty: boolean;
  saving?: boolean;
  /** Above the buttons, which stay where they are. */
  errorText?: string;
  saveText: string;
  canSave?: boolean;
  /** Saving takes something away for good. */
  destructive?: boolean;
  /** Resolves to true when the editor can close. */
  onSave: () => Promise<boolean>;
  /** Where to go after saving and when leaving. Both go back unless told otherwise. */
  onSaved?: () => void;
  onClose?: () => void;
  children: React.ReactNode;
}

/**
 * A page with Cancel and Save at the bottom. It asks before changes are lost.
 *
 * It isn't exported by `lib/krtek`, because it uses components that use those.
 */
export function EditorPage({
  title,
  dirty,
  saving = false,
  errorText,
  saveText,
  canSave = true,
  destructive = false,
  onSave,
  onSaved,
  onClose,
  children,
}: EditorPageProps) {
  const back = usePopOrMain();
  const { asking, keepEditing, discard } = useLeaveQuestion(dirty, saving);
  const isOpen = React.useRef(false);

  React.useEffect(() => {
    isOpen.current = true;
    return () => {
      isOpen.current = false;
    };
  }, []);

  const close = React.useCallback(() => leaveGuard.leave(onClose ?? back), [onClose, back]);
  const save = React.useCallback(async () => {
    // Losing the daemon closes every page, and then there is nothing left to go back from.
    if ((await onSave()) && isOpen.current) {
      leaveGuard.release();
      (onSaved ?? back)();
    }
  }, [onSave, onSaved, back]);

  return (
    <View backgroundColor="darkBlue">
      <BackAction action={close}>
        <NavigationContainer>
          <AppNavigationHeader title={title} />
          <SettingsNavigationScrollbars fillContainer>
            {/* What is typed while saving would be lost when the page closes. */}
            <StyledBody inert={saving}>{children}</StyledBody>
          </SettingsNavigationScrollbars>
          <StyledFooter>
            {errorText && (
              <Note $color="nosePink" role="alert">
                {errorText}
              </Note>
            )}
            <ActionButtonPair>
              <ActionButton $variant="cancel" onClick={close}>
                {messages.gettext('Cancel')}
              </ActionButton>
              <ActionButton
                $variant={destructive ? 'destructive' : 'main'}
                disabled={!canSave && !saving}
                onClick={save}>
                {saveText}
              </ActionButton>
            </ActionButtonPair>
          </StyledFooter>
        </NavigationContainer>
      </BackAction>
      <ConfirmDialog
        open={asking}
        title={messages.pgettext('local-network-rules-feature', 'Discard changes?')}
        cancelText={messages.pgettext('local-network-rules-feature', 'Keep editing')}
        confirmText={messages.pgettext('local-network-rules-feature', 'Discard')}
        destructive
        onCancel={keepEditing}
        onConfirm={discard}
      />
    </View>
  );
}
