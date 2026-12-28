import { messages } from '../../../../../shared/gettext';
import { Dialog } from '../../../../lib/components/dialog';
import { SteadyText } from '../../../steady-text';
import type { ApiAccessMethodTestingState } from '../types';

const states: ApiAccessMethodTestingState[] = ['testing', 'success', 'failure'];

export function getTestingDialogTitle(type: ApiAccessMethodTestingState, newMethod: boolean) {
  return (
    <Dialog.Subtitle>
      <SteadyText
        texts={states.map((state) => getTitle(state, newMethod))}
        shown={states.indexOf(type)}
      />
    </Dialog.Subtitle>
  );
}

function getTitle(type: ApiAccessMethodTestingState, newMethod: boolean): string {
  switch (type) {
    case 'success':
      return newMethod
        ? messages.pgettext('api-access-methods-view', 'API reachable, adding method…')
        : messages.pgettext('api-access-methods-view', 'API reachable, saving method…');
    case 'failure':
      return newMethod
        ? messages.pgettext('api-access-methods-view', 'API unreachable, add anyway?')
        : messages.pgettext('api-access-methods-view', 'API unreachable, save anyway?');
    case 'testing':
      return messages.pgettext('api-access-methods-view', 'Testing method...');
    default:
      return type satisfies never;
  }
}
