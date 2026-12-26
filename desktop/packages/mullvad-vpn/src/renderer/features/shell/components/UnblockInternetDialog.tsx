import { messages } from '../../../../shared/gettext';
import { StatusDialog } from '../../../components/status-dialog';

interface UnblockInternetDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
}

// Asks before login is opened for a removed device, since that also unblocks the internet.
export function UnblockInternetDialog({
  open,
  onOpenChange,
  onConfirm,
}: UnblockInternetDialogProps) {
  return (
    <StatusDialog variant="info" open={open} onOpenChange={onOpenChange}>
      <StatusDialog.Text>
        {messages.pgettext(
          'device-management',
          'Going to login will unblock the Internet on this device.',
        )}
      </StatusDialog.Text>
      <StatusDialog.ButtonGroup>
        <StatusDialog.Button color="destructive" onClick={onConfirm}>
          <StatusDialog.Button.Text>
            {messages.pgettext('device-management', 'Go to login')}
          </StatusDialog.Button.Text>
        </StatusDialog.Button>
        <StatusDialog.CloseButton>
          <StatusDialog.CloseButton.Text>{messages.gettext('Back')}</StatusDialog.CloseButton.Text>
        </StatusDialog.CloseButton>
      </StatusDialog.ButtonGroup>
    </StatusDialog>
  );
}
