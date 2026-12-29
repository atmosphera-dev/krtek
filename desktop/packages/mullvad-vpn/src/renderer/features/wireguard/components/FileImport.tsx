import React from 'react';

import { messages } from '../../../../shared/gettext';
import { PlainHeading } from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { getWireGuardSettingsTitle } from '../utils';
import { ReadingNote } from './ReadingNote';

interface FileImportProps {
  reading: boolean;
  errorText?: string;
  onChooseFile: () => Promise<void>;
  onClose: () => void;
}

/** 3d, after a file that could not be used. */
export function FileImport({ reading, errorText, onChooseFile, onClose }: FileImportProps) {
  const chooseAnother = React.useCallback(async () => {
    await onChooseFile();
    return false;
  }, [onChooseFile]);

  return (
    <EditorPage
      title={getWireGuardSettingsTitle()}
      dirty={false}
      errorText={errorText}
      saveText={messages.pgettext('wireguard-tunnel-feature', 'Choose another file')}
      onSave={chooseAnother}
      onClose={onClose}>
      <PlainHeading>
        {messages.pgettext('wireguard-tunnel-feature', 'Choose .conf or .vpn file')}
      </PlainHeading>
      <ReadingNote reading={reading} />
    </EditorPage>
  );
}
