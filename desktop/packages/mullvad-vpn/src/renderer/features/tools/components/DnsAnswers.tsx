import { messages } from '../../../../shared/gettext';
import { Group, Section, SectionHeading } from '../../../lib/krtek';
import { ToolLine, ToolRow } from './ToolRow';

export interface DnsAnswerEntry {
  familyText: string;
  statusText: string;
  succeeded: boolean;
  detailText?: string;
  addresses: string[];
  isEmpty: boolean;
}

export interface DnsAnswersProps {
  answers: DnsAnswerEntry[];
  latencyText?: string;
  errorText?: string;
}

export function DnsAnswers({ answers, latencyText, errorText }: DnsAnswersProps) {
  return (
    <Section role="status" aria-live="polite" data-testid="dns-answers">
      <SectionHeading>{messages.pgettext('tools-feature', 'Answers')}</SectionHeading>
      <Group>
        {errorText && <ToolRow title={errorText} />}
        {answers.map((answer) => (
          <ToolRow key={answer.familyText} title={answer.familyText} data-testid="dns-answer">
            <ToolLine tone={answer.succeeded ? 'normal' : 'error'}>{answer.statusText}</ToolLine>
            {answer.detailText && <ToolLine tone="error">{answer.detailText}</ToolLine>}
            {answer.addresses.map((address) => (
              <ToolLine key={address} tone="value">
                {address}
              </ToolLine>
            ))}
            {answer.isEmpty && (
              <ToolLine>{messages.pgettext('tools-feature', 'No records')}</ToolLine>
            )}
          </ToolRow>
        ))}
        {latencyText && (
          <ToolRow title={messages.pgettext('tools-feature', 'Latency')}>
            <ToolLine>{latencyText}</ToolLine>
          </ToolRow>
        )}
      </Group>
    </Section>
  );
}
