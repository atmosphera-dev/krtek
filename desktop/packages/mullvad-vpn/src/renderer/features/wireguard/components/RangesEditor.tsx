import { messages } from '../../../../shared/gettext';
import { WireGuardTunnel } from '../../../../shared/private-networks/types';
import { EditorPage } from '../../../lib/krtek/editor';
import { useRangesEditor } from '../../private-networks/hooks';
import { RangeFields } from './RangeFields';

/** "Edit routed ranges", the page under 3n. */
export function RangesEditor({ tunnel }: { tunnel: WireGuardTunnel }) {
  const editor = useRangesEditor(tunnel);

  return (
    <EditorPage
      title={messages.pgettext('wireguard-tunnel-feature', 'Edit routed ranges')}
      dirty={editor.dirty}
      saving={editor.saving}
      errorText={editor.errorText}
      saveText={messages.pgettext('wireguard-tunnel-feature', 'Save ranges')}
      canSave={editor.dirty && !editor.saving}
      onSave={editor.save}>
      <RangeFields
        ranges={editor.ranges}
        defaultRoutes={editor.defaultRoutes}
        allowedIps={tunnel.peerAllowedIps}
        problemText={editor.rangeProblemText}
        disabled={editor.saving}
        onChange={editor.setRanges}
      />
    </EditorPage>
  );
}
