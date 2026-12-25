import React from 'react';

import { messages } from '../../../../shared/gettext';
import { LocalNetworkAccess, LocalRule } from '../../../../shared/private-networks/types';
import { RoutePath } from '../../../../shared/routes';
import { Note, SplitDnsFields } from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useSplitDnsEditor } from '../../private-networks/hooks';
import { useOpenFromShell } from '../../shell/hooks';

interface SplitDnsEditorPageProps {
  /** The settings when the editor opened. */
  opened: LocalNetworkAccess;
  /** Opened by the switch, because the stored settings were not complete. */
  turnOn?: boolean;
  /** A new rule to save together with split DNS. */
  stagedRule?: LocalRule;
  onEditStagedRule?: () => void;
  onSaved?: () => void;
  onClose?: () => void;
}

export function SplitDnsEditorPage({
  opened,
  turnOn,
  stagedRule,
  onEditStagedRule,
  onSaved,
  onClose,
}: SplitDnsEditorPageProps) {
  const editor = useSplitDnsEditor(opened, { turnOn, stagedRule });
  const openRules = useOpenFromShell(RoutePath.localNetworkSharing);

  return (
    <EditorPage
      title={
        editor.turnsOn
          ? messages.pgettext('split-dns-feature', 'Split DNS')
          : messages.pgettext('split-dns-feature', 'Edit Split DNS')
      }
      dirty={editor.dirty}
      saving={editor.saving}
      errorText={editor.errorText}
      saveText={messages.pgettext('split-dns-feature', 'Save')}
      canSave={editor.canSave}
      onSave={editor.save}
      onSaved={onSaved}
      onClose={onClose}>
      <SplitDnsFields
        draft={editor.draft}
        rules={editor.rules}
        tunnel={editor.tunnel}
        paths={editor.paths}
        explicitPath={editor.explicitPath}
        turnsOn={editor.turnsOn}
        onUpdate={editor.update}
        onEditRules={onEditStagedRule ?? openRules}
      />
      {editor.savesRule && (
        <Note>
          {messages.pgettext(
            'split-dns-feature',
            'Saving adds the local network rule and updates Split DNS together.',
          )}
        </Note>
      )}
    </EditorPage>
  );
}
