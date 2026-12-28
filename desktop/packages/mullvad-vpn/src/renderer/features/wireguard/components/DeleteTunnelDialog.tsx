import React from 'react';

import { messages } from '../../../../shared/gettext';
import { ConfirmDialog } from '../../../lib/krtek';
import { useWireGuardTunnel } from '../../private-networks/hooks';

interface DeleteTunnelDialogProps {
  open: boolean;
  /** The tunnel that the question is about. */
  tunnelId: string;
  details: ReturnType<typeof useWireGuardTunnel>;
  onClose: () => void;
}

/** 3m. It stays open to say why a tunnel could not be deleted. */
export function DeleteTunnelDialog({
  open,
  tunnelId,
  details: { deleteTunnel, busy, errorText },
  onClose,
}: DeleteTunnelDialogProps) {
  const [tried, setTried] = React.useState(false);

  const confirm = React.useCallback(async () => {
    if (busy) {
      return;
    }
    const deleted = await deleteTunnel(tunnelId);
    setTried(!deleted);
    if (deleted) {
      onClose();
    }
  }, [busy, deleteTunnel, tunnelId, onClose]);
  const cancel = React.useCallback(() => {
    setTried(false);
    onClose();
  }, [onClose]);

  return (
    <ConfirmDialog
      open={open}
      title={messages.pgettext('wireguard-tunnel-feature', 'Delete WireGuard tunnel?')}
      text={messages.pgettext(
        'wireguard-tunnel-feature',
        'This removes the WireGuard tunnel configuration and its keys.',
      )}
      errorText={tried ? errorText : undefined}
      cancelText={messages.gettext('Cancel')}
      confirmText={messages.pgettext('wireguard-tunnel-feature', 'Delete')}
      destructive
      onCancel={cancel}
      onConfirm={confirm}
    />
  );
}
