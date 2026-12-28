import { messages } from '../../../../../shared/gettext';
import { Button } from '../../../../lib/components';
import type { ApiAccessMethodTestingState } from '../types';

// Both buttons are always there. Otherwise Save would appear under the mouse when the test fails.
export function getTestingDialogButtons(
  type: ApiAccessMethodTestingState,
  save: () => void,
  cancel: () => void,
) {
  return [
    <Button key="confirm" color="success" onClick={save} disabled={type !== 'failure'}>
      <Button.Text>{messages.gettext('Save')}</Button.Text>
    </Button>,
    <Button key="cancel" onClick={cancel} disabled={type === 'success'}>
      <Button.Text>{messages.gettext('Cancel')}</Button.Text>
    </Button>,
  ];
}
