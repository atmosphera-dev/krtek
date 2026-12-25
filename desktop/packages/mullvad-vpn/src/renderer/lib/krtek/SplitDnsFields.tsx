import React from 'react';
import { sprintf } from 'sprintf-js';

import { messages } from '../../../shared/gettext';
import { LocalRule, SplitDnsPath } from '../../../shared/private-networks/types';
import { Row } from '../../features/private-networks/utils/rows';
import {
  domainRowProblem,
  selectPath,
  SplitDnsDraft,
} from '../../features/private-networks/utils/split-dns-draft';
import { splitDnsFields } from '../../features/private-networks/utils/split-dns-fields';
import { SplitDnsTunnel } from '../../features/private-networks/utils/split-dns-policy';
import { domainHelp, problemText, splitDnsPathText } from '../../features/private-networks/utils/texts';
import { Dropdown } from './Dropdown';
import { OutlinedField } from './Field';
import { RepeatedFields } from './RepeatedFields';
import { LocalRuleNote, localRuleNote } from './split-dns-notes';
import { TextAction } from './TextAction';
import { Note, Section, SectionHeading } from './Texts';

export interface SplitDnsFieldsProps {
  draft: SplitDnsDraft;
  rules: LocalRule[];
  /** The saved tunnel, or the one that is being imported. */
  tunnel?: SplitDnsTunnel;
  paths: SplitDnsPath[];
  explicitPath: boolean;
  /** Whether saving also turns split DNS on. */
  turnsOn?: boolean;
  onUpdate: (change: (draft: SplitDnsDraft) => SplitDnsDraft) => void;
  /** Opens the local network rules, where that is possible. */
  onEditRules?: () => void;
}

// The fields of split DNS, for its own editor and for the review of an import.
export function SplitDnsFields({
  draft,
  rules,
  tunnel,
  paths,
  explicitPath,
  turnsOn = false,
  onUpdate,
  onEditRules,
}: SplitDnsFieldsProps) {
  const fields = splitDnsFields(draft, rules, tunnel, paths);
  const ruleNote = localRuleNote(draft, rules);
  const tunnelId = tunnel?.id;

  const setDomains = React.useCallback(
    (domains: Row[]) => onUpdate((draft) => ({ ...draft, domains })),
    [onUpdate],
  );
  const setResolver = React.useCallback(
    (resolver: string) =>
      onUpdate((draft) => ({ ...draft, resolver, importedResolver: false })),
    [onUpdate],
  );
  const setPath = React.useCallback(
    (path: SplitDnsPath) => onUpdate((draft) => selectPath(draft, path, tunnelId, explicitPath)),
    [onUpdate, tunnelId, explicitPath],
  );
  const setRule = React.useCallback(
    (localRuleId: string) =>
      onUpdate((draft) => ({ ...draft, localRuleId, explicitLocalRule: true })),
    [onUpdate],
  );

  const domainProblemText = React.useCallback(
    (row: Row) => {
      const problem = domainRowProblem(draft, row);
      return problem && problemText(problem);
    },
    [draft],
  );

  return (
    <>
      <Section>
        <SectionHeading>{messages.pgettext('split-dns-feature', 'Domains')}</SectionHeading>
        <RepeatedFields
          rows={draft.domains}
          onChange={setDomains}
          label={messages.pgettext('split-dns-feature', 'Domain')}
          placeholder="home.arpa"
          addText={messages.pgettext('split-dns-feature', 'Add domain')}
          removeText={removeDomainText}
          problemText={domainProblemText}
          hint={rowDomainHelp}
          data-testid="split-dns-domain"
        />
      </Section>
      <Section>
        <SectionHeading>{messages.pgettext('split-dns-feature', 'DNS server')}</SectionHeading>
        <OutlinedField
          label={messages.pgettext('split-dns-feature', 'DNS server IP')}
          placeholder="192.168.1.1"
          value={draft.resolver}
          onValueChange={setResolver}
          problemText={fields.resolverProblemText}
          hint={
            draft.importedResolver
              ? messages.pgettext('split-dns-feature', 'From your WireGuard profile.')
              : messages.pgettext(
                  'split-dns-feature',
                  'Enter the IP address of your router or DNS server.',
                )
          }
          data-testid="split-dns-resolver"
        />
      </Section>
      <Section>
        <SectionHeading>{messages.pgettext('split-dns-feature', 'Connection')}</SectionHeading>
        <Dropdown
          label={messages.pgettext('split-dns-feature', 'Connection')}
          options={fields.paths.map(({ path, text, help }) => ({ value: path, text, help }))}
          value={fields.selectedPath}
          placeholder={splitDnsPathText(draft.path)}
          onSelect={setPath}
          data-testid="split-dns-path"
        />
        <Note>{fields.pathHelp}</Note>
        {rules.length > 0 && (
          <>
            <SectionHeading>
              {messages.pgettext('split-dns-feature', 'Local network')}
            </SectionHeading>
            <Dropdown
              label={messages.pgettext('split-dns-feature', 'Local network')}
              options={fields.rules.map(({ id, text }) => ({ value: id, text }))}
              value={fields.showRules ? fields.selectedRuleId : undefined}
              placeholder={messages.pgettext('split-dns-feature', 'Choose a local network')}
              // Doesn't apply to every connection, and then it is dimmed instead of removed.
              disabled={!fields.showRules || !fields.canChooseRule}
              onSelect={setRule}
              data-testid="split-dns-rule"
            />
          </>
        )}
        {/* Below the controls, so that none of them moves when one of these appears. */}
        {ruleNote && <Note>{localRuleNoteText(ruleNote)}</Note>}
        {fields.pathProblemText && <Note>{fields.pathProblemText}</Note>}
        {fields.tunnelIsOff && (
          <Note>{messages.pgettext('split-dns-feature', 'WireGuard is off.')}</Note>
        )}
        {onEditRules && (ruleNote === 'not-covered' || ruleNote === 'selected-not-covered') && (
          <TextAction onClick={onEditRules}>
            {messages.pgettext('split-dns-feature', 'Edit local rules')}
          </TextAction>
        )}
      </Section>
      <Note>
        {messages.pgettext(
          'split-dns-feature',
          'If the server can’t be reached, Krtek won’t ask another DNS server.',
        )}
      </Note>
      {turnsOn && (
        <Note>{messages.pgettext('split-dns-feature', 'Save turns on Split DNS.')}</Note>
      )}
    </>
  );
}

function rowDomainHelp(row: Row): string | undefined {
  return domainHelp(row.text);
}

function removeDomainText(position: number): string {
  return sprintf(
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(position)d - which of the domains in the list, counted from 1
    messages.pgettext('split-dns-feature', 'Remove domain %(position)d'),
    { position },
  );
}

function localRuleNoteText(note: LocalRuleNote): string {
  switch (note) {
    case 'needs-resolver':
      return messages.pgettext(
        'split-dns-feature',
        'Enter the DNS server IP to find a local rule.',
      );
    case 'not-covered':
      return messages.pgettext('split-dns-feature', 'No local rule includes this IP.');
    case 'selected-not-covered':
      return messages.pgettext(
        'split-dns-feature',
        'The selected local rule doesn’t include this IP.',
      );
    case 'rule-off':
      return messages.pgettext('split-dns-feature', 'This local rule is off.');
  }
}
