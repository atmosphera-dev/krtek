import React from 'react';

import { messages } from '../../../../shared/gettext';
import { LocalNetworkAccess, LocalRule } from '../../../../shared/private-networks/types';
import { RoutePath } from '../../../../shared/routes';
import { Note, SplitDnsFields } from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useSplitDnsEditor } from '../../private-networks/hooks';
import { SplitDnsDraft } from '../../private-networks/utils/split-dns-draft';
import { useOpenFromShell } from '../../shell/hooks';

interface SplitDnsEditorPageProps {
  /** The settings when the editor opened. */
  opened: LocalNetworkAccess;
  /** Opened by the switch, because the stored settings were not complete. */
  turnOn?: boolean;
  /** A new rule to save together with split DNS. */
  stagedRule?: LocalRule;
  /** What was typed before the user went back to the rule. */
  draft?: SplitDnsDraft;
  onEditStagedRule?: (draft: SplitDnsDraft) => void;
  onSaved?: () => void;
  onClose?: () => void;
}

export function SplitDnsEditorPage({
  opened,
  turnOn,
  stagedRule,
  draft,
  onEditStagedRule,
  onSaved,
  onClose,
}: SplitDnsEditorPageProps) {
  const editor = useSplitDnsEditor(opened, { turnOn, stagedRule, draft });
  const openRules = useOpenFromShell(RoutePath.localNetworkSharing);
  const editedDraft = editor.draft;
  const editStagedRule = React.useCallback(
    () => onEditStagedRule?.(editedDraft),
    [onEditStagedRule, editedDraft],
  );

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
        onEditRules={onEditStagedRule ? editStagedRule : openRules}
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
