import React from 'react';

import { useWireGuardImport, useWireGuardTunnel } from '../../../features/private-networks/hooks';
import { Page } from '../../../features/shell';
import { getImportPage, getWireGuardSettingsTitle, ImportForm } from '../../../features/wireguard';
import {
  FileImport,
  ImportChoices,
  ImportReview,
  ManualImport,
  PasteImport,
  TunnelDetails,
} from '../../../features/wireguard/components';
import { useExclusiveTask } from '../../../lib/hooks/use-exclusive-task';
import { Note } from '../../../lib/krtek';

/**
 * The tunnel, or the ways to add one. The pages of an import are part of this view instead of the
 * navigation history, because nothing about an import may outlive it.
 */
export function WireGuardSettingsView() {
  const details = useWireGuardTunnel();
  const wireGuardImport = useWireGuardImport();
  const [form, setForm] = React.useState<ImportForm>();
  // Saved, but the daemon has not sent the new settings yet.
  const [saved, setSaved] = React.useState(false);

  const { condition, conditionText, tunnel } = details;
  const { previewing, errorText, support, previewFile, cancel } = wireGuardImport;

  if (saved && tunnel) {
    setSaved(false);
  }

  const paste = React.useCallback(() => setForm('paste'), []);
  const enterManually = React.useCallback(() => setForm('manual'), []);
  const [chooseFile, choosingFile] = useExclusiveTask(async () => {
    await previewFile();
  });
  const close = React.useCallback(() => {
    cancel();
    setForm(undefined);
  }, [cancel]);
  const onSaved = React.useCallback(() => {
    setForm(undefined);
    setSaved(true);
  }, []);

  switch (getImportPage(form, wireGuardImport)) {
    case 'review':
      return <ImportReview wireGuardImport={wireGuardImport} onSaved={onSaved} onClose={close} />;
    case 'paste':
      return (
        <PasteImport
          reading={previewing}
          errorText={errorText}
          onReview={wireGuardImport.previewText}
          onClose={close}
        />
      );
    case 'manual':
      return (
        <ManualImport
          reading={previewing}
          errorText={errorText}
          onReview={wireGuardImport.previewManual}
          onClose={close}
        />
      );
    case 'file':
      return (
        <FileImport
          reading={choosingFile}
          errorText={errorText}
          onChooseFile={chooseFile}
          onClose={close}
        />
      );
    case undefined:
      return (
        <Page title={getWireGuardSettingsTitle()}>
          {tunnel ? (
            <TunnelDetails tunnel={tunnel} details={details} />
          ) : condition === 'unreadable' || condition === 'invalid' ? (
            <Note $color="nosePink">{conditionText}</Note>
          ) : (
            condition !== 'loading' &&
            !saved && (
              <ImportChoices
                disabled={choosingFile || support === 'unsupported'}
                unavailableText={
                  support === 'unsupported' ? wireGuardImport.unsupportedText : undefined
                }
                onPaste={paste}
                onChooseFile={chooseFile}
                onEnterManually={enterManually}
              />
            )
          )}
        </Page>
      );
  }
}
