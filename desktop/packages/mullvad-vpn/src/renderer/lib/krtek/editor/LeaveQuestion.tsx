import { messages } from '../../../../shared/gettext';
import { ConfirmDialog } from '../ConfirmDialog';
import { useLeaveQuestion } from './use-leave-question';

export interface LeaveQuestionProps {
  /** Whether there is something to lose. */
  dirty: boolean;
  saving?: boolean;
}

/** Asks before the changes on a page are lost, whichever way the user leaves it. */
export function LeaveQuestion({ dirty, saving = false }: LeaveQuestionProps) {
  const { asking, keepEditing, discard } = useLeaveQuestion(dirty, saving);

  return (
    <ConfirmDialog
      open={asking}
      title={messages.pgettext('local-network-rules-feature', 'Discard changes?')}
      cancelText={messages.pgettext('local-network-rules-feature', 'Keep editing')}
      confirmText={messages.pgettext('local-network-rules-feature', 'Discard')}
      destructive
      onCancel={keepEditing}
      onConfirm={discard}
    />
  );
}
