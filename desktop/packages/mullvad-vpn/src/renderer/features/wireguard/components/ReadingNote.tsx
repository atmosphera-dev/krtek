import { messages } from '../../../../shared/gettext';
import { Note } from '../../../lib/krtek';

export function ReadingNote({ reading }: { reading: boolean }) {
  return (
    <Note role="status">
      {reading && messages.pgettext('wireguard-tunnel-feature', 'Reading configuration...')}
    </Note>
  );
}
