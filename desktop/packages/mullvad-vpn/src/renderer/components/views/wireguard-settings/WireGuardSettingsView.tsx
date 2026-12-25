import React from 'react';

import { useWireGuardImport, useWireGuardTunnel } from '../../../features/private-networks/hooks';
import { Page } from '../../../features/shell';
import { getWireGuardSettingsTitle } from '../../../features/wireguard';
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

/** The ways to add a tunnel that have a page of their own. */
type ImportPage = 'paste' | 'manual' | 'file';

/**
 * The tunnel, or the ways to add one. The pages of an import are part of this view instead of the
 * navigation history, because nothing about an import may outlive it.
 */
export function WireGuardSettingsView() {
  const details = useWireGuardTunnel();
  const wireGuardImport = useWireGuardImport();
  const [importPage, setImportPage] = React.useState<ImportPage>();
  // Saved, but the daemon has not sent the new settings yet.
  const [saved, setSaved] = React.useState(false);

  const { condition, conditionText, tunnel } = details;
  const {
    preview,
    previewing,
    errorText,
    support,
    previewFile,
    cancel,
    save: saveImport,
  } = wireGuardImport;

  // The review takes over, and there is no way back to a page that had the keys.
  if (preview && importPage) {
    setImportPage(undefined);
  }
  if (saved && tunnel) {
    setSaved(false);
  }

  const paste = React.useCallback(() => setImportPage('paste'), []);
  const enterManually = React.useCallback(() => setImportPage('manual'), []);
  const [chooseFile, choosingFile] = useExclusiveTask(async () => {
    // Resolves after the file was read. The page is only seen when that failed.
    if (await previewFile()) {
      setImportPage('file');
    }
  });
  const [chooseAnotherFile] = useExclusiveTask(async () => {
    await previewFile();
  });
  const close = React.useCallback(() => {
    cancel();
    setImportPage(undefined);
  }, [cancel]);
  const save = React.useCallback(async () => {
    const isSaved = await saveImport();
    setSaved(isSaved);
    return isSaved;
  }, [saveImport]);

  if (preview) {
    return (
      <ImportReview
        preview={preview}
        wireGuardImport={wireGuardImport}
        onSave={save}
        onClose={close}
      />
    );
  }

  switch (importPage) {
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
          reading={previewing}
          errorText={errorText}
          onChooseFile={chooseAnotherFile}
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
