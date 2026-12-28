import React from 'react';

import { messages } from '../../../../shared/gettext';
import { WireGuardTunnel } from '../../../../shared/private-networks/types';
import { ConfirmDialog } from '../../../lib/krtek';
import { useWireGuardTunnel } from '../../private-networks/hooks';

interface DeleteTunnelDialogProps {
  open: boolean;
  /** The tunnel that the question is about. */
  tunnel: WireGuardTunnel;
  details: ReturnType<typeof useWireGuardTunnel>;
  /** Asks the same about the tunnel that is there now. */
  onAskAgain: () => void;
  onClose: () => void;
}

/** 3m. It stays open to say why a tunnel could not be deleted. */
export function DeleteTunnelDialog({
  open,
  tunnel,
  details: { deleteTunnel, busy, errorText, mustAskAgain },
  onAskAgain,
  onClose,
}: DeleteTunnelDialogProps) {
  const [tried, setTried] = React.useState(false);

  const confirm = React.useCallback(async () => {
    if (busy) {
      return;
    }
    if (tried && mustAskAgain) {
      setTried(false);
      onAskAgain();
      return;
    }
    const deleted = await deleteTunnel(tunnel);
    setTried(!deleted);
    if (deleted) {
      onClose();
    }
  }, [busy, tried, mustAskAgain, deleteTunnel, tunnel, onAskAgain, onClose]);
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
