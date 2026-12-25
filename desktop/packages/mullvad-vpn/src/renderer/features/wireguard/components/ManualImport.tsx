import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { ManualTunnelInput } from '../../../../shared/private-networks/types';
import { PlainHeading } from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useClearedOnLeave } from '../hooks';
import {
  getWireGuardSettingsTitle,
  manualFieldLabel,
  manualFields,
  manualInputProgress,
  readManualInput,
} from '../utils';
import { ConfigField } from './ConfigField';
import { ImportFormProps } from './PasteImport';
import { ReadingNote } from './ReadingNote';

const StyledForm = styled.form({
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
});

/** 3e. Only whether something was typed is remembered, never what. */
export function ManualImport({
  reading,
  errorText,
  onReview,
  onClose,
}: ImportFormProps<ManualTunnelInput>) {
  const formRef = useClearedOnLeave();
  const [{ started, complete }, setProgress] = React.useState({ started: false, complete: false });

  const onInput = React.useCallback((event: React.FormEvent<HTMLFormElement>) => {
    const { started, complete } = manualInputProgress(
      readManualInput(new FormData(event.currentTarget)),
    );
    setProgress((progress) =>
      progress.started === started && progress.complete === complete
        ? progress
        : { started, complete },
    );
  }, []);
  const review = React.useCallback(async () => {
    if (formRef.current) {
      await onReview(readManualInput(new FormData(formRef.current)));
    }
    return false;
  }, [onReview, formRef]);

  return (
    <EditorPage
      title={getWireGuardSettingsTitle()}
      dirty={started}
      errorText={errorText}
      saveText={messages.pgettext('wireguard-tunnel-feature', 'Review configuration')}
      canSave={complete && !reading}
      onSave={review}
      onClose={onClose}>
      <PlainHeading>{messages.pgettext('wireguard-tunnel-feature', 'Enter manually')}</PlainHeading>
      <StyledForm ref={formRef} onInput={onInput}>
        {manualFields.map(({ name, secret }, index) => (
          <ConfigField
            key={name}
            name={name}
            label={manualFieldLabel(name)}
            secret={secret}
            autoFocus={index === 0}
            disabled={reading}
          />
        ))}
      </StyledForm>
      <ReadingNote reading={reading} />
    </EditorPage>
  );
}
