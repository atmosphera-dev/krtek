import { sprintf } from 'sprintf-js';

import { messages } from '../../../../../shared/gettext';
import { Dialog } from '../../../../lib/components/dialog';
import { SteadyText } from '../../../steady-text';
import type { ApiAccessMethodTestingState } from '../types';

export function getTestingDialogText(
  type: ApiAccessMethodTestingState,
  newMethod: boolean,
  name: string,
) {
  const failureText = newMethod
    ? sprintf(
        messages.pgettext(
          'api-access-methods-view',
          'The API could not be reached using the %(name)s method.',
        ),
        { name },
      )
    : sprintf(
        // TRANSLATORS: %(save)s - Will be replaced with the translation for the word "Save".
        messages.pgettext(
          'api-access-methods-view',
          'Clicking “%(save)s” changes the in use method.',
        ),
        { save: messages.gettext('Save') },
      );

  // Always takes its space, so that the buttons stay in place when the test fails.
  return (
    <Dialog.Text>
      <SteadyText texts={[failureText]} shown={type === 'failure' ? 0 : -1} />
    </Dialog.Text>
  );
}
