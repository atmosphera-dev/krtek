import { messages } from '../../../../shared/gettext';
import { Note, OutlinedDangerButton, Section } from '../../../lib/krtek';
import { useQuit } from '../hooks';

export function QuitButton() {
  const { disconnects, quit, quitting, errorText } = useQuit();

  return (
    <Section>
      <OutlinedDangerButton disabled={quitting} onClick={quit} data-testid="quit-button">
        {disconnects ? messages.gettext('Disconnect & quit') : messages.gettext('Quit')}
      </OutlinedDangerButton>
      <div role="alert">{errorText && <Note $color="nosePink">{errorText}</Note>}</div>
    </Section>
  );
}
