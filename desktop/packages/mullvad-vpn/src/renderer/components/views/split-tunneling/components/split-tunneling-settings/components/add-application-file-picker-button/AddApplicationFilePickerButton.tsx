import { messages } from '../../../../../../../../shared/gettext';
import { Button } from '../../../../../../../lib/components';
import { useAddWithFilePicker } from '../../hooks';

export function AddApplicationFilePickerButton() {
  const addWithFilePicker = useAddWithFilePicker();

  return (
    <Button onClick={addWithFilePicker}>
      <Button.Text>{messages.pgettext('split-tunneling-view', 'Find another app')}</Button.Text>
    </Button>
  );
}
