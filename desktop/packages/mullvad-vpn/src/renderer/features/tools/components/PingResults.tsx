import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { colors, krtekType } from '../../../lib/foundations';
import { Group, Section, SectionHeading } from '../../../lib/krtek';
import { Detail } from '../utils/texts';
import { ToolLine } from './ToolRow';

const StyledResults = styled(Group)({
  display: 'flex',
  flexDirection: 'column',
  gap: '6px',
  padding: '12px 16px',
  overflowWrap: 'anywhere',
  color: colors.ink,
  // One text, not rows.
  '&& > * + *': {
    borderTop: 0,
  },
});

const StyledProbe = styled.span(krtekType.text, {
  display: 'flex',
  gap: '16px',
});

const StyledTotals = styled.div({
  display: 'flex',
  flexDirection: 'column',
  gap: '6px',
});

const StyledCounts = styled.span(krtekType.body);

export interface PingResultsProps {
  destination?: string;
  probes: Detail[];
  countsText?: string;
  averageText?: string;
  messageText?: string;
}

// Android's PingResults. It only grows downwards while a ping runs.
export function PingResults({
  destination,
  probes,
  countsText,
  averageText,
  messageText,
}: PingResultsProps) {
  return (
    <Section data-testid="ping-results">
      <SectionHeading>{messages.pgettext('tools-feature', 'Results')}</SectionHeading>
      <StyledResults>
        {destination === undefined ? (
          <StyledCounts>{messages.pgettext('tools-feature', 'No ping sent')}</StyledCounts>
        ) : (
          <>
            <ToolLine>{messages.pgettext('tools-feature', 'Resolved IP')}</ToolLine>
            <ToolLine tone="value" data-testid="ping-destination">
              {destination}
            </ToolLine>
          </>
        )}
        {probes.map(({ text, error }, index) => (
          <StyledProbe key={index} data-testid="ping-probe">
            <span>
              {sprintf(
                // TRANSLATORS: The number of a packet in a ping.
                // TRANSLATORS: Available placeholders:
                // TRANSLATORS: %(number)d - 1 for the first packet
                messages.pgettext('tools-feature', 'seq=%(number)d'),
                { number: index + 1 },
              )}
            </span>
            <ToolLine tone={error ? 'error' : 'normal'}>{text}</ToolLine>
          </StyledProbe>
        ))}
        <StyledTotals role="status" aria-live="polite" data-testid="ping-totals">
          {countsText && <StyledCounts>{countsText}</StyledCounts>}
          {averageText && <ToolLine>{averageText}</ToolLine>}
          {messageText && <ToolLine tone="error">{messageText}</ToolLine>}
        </StyledTotals>
      </StyledResults>
    </Section>
  );
}
