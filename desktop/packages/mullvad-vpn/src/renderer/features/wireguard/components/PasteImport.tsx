import React from 'react';

import { messages } from '../../../../shared/gettext';
import { PlainHeading } from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useClearedOnLeave } from '../hooks';
import { getWireGuardSettingsTitle } from '../utils';
import { ConfigTextArea } from './ConfigField';
import { ReadingNote } from './ReadingNote';

const FIELD = 'configuration';

export interface ImportFormProps<T> {
  reading: boolean;
  errorText?: string;
  onReview: (input: T) => Promise<void>;
  onClose: () => void;
}

/** 3c. Leaving drops the text without a question, since it can be pasted again. */
export function PasteImport({ reading, errorText, onReview, onClose }: ImportFormProps<string>) {
  const formRef = useClearedOnLeave();
  const [filled, setFilled] = React.useState(false);

  const readText = React.useCallback(() => {
    const text = formRef.current && new FormData(formRef.current).get(FIELD);
    return typeof text === 'string' ? text : '';
  }, [formRef]);
  const onInput = React.useCallback(() => setFilled(readText().trim() !== ''), [readText]);
  const review = React.useCallback(async () => {
    await onReview(readText());
    return false;
  }, [onReview, readText]);

  return (
    <EditorPage
      title={getWireGuardSettingsTitle()}
      dirty={false}
      errorText={errorText}
      saveText={messages.pgettext('wireguard-tunnel-feature', 'Review configuration')}
      canSave={filled}
      onSave={review}
      onClose={onClose}>
      <PlainHeading>
        {messages.pgettext('wireguard-tunnel-feature', 'Paste configuration or link')}
      </PlainHeading>
      <form ref={formRef} onInput={onInput}>
        <ConfigTextArea
          name={FIELD}
          label={messages.pgettext('wireguard-tunnel-feature', 'Configuration or Amnezia link')}
          autoFocus
          readOnly={reading}
        />
      </form>
      <ReadingNote reading={reading} />
    </EditorPage>
  );
}
