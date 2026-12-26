import React from 'react';
import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { colors, krtekType } from '../../../lib/foundations';
import { Group, MaterialIcon, RepeatedFields, Section, SectionHeading } from '../../../lib/krtek';
import { rangesOutside } from '../../private-networks/utils/ranges';
import { Row } from '../../private-networks/utils/rows';

const StyledDefaultRoute = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '10px',
  minHeight: '56px',
  padding: '6px 8px 6px 16px',
  '& > *': {
    opacity: 0.4,
  },
});

const StyledTexts = styled.span({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  minWidth: 0,
});

const StyledRange = styled.span(krtekType.body, {
  color: colors.ink,
});

const StyledHelp = styled.span(krtekType.text, {
  color: colors.value,
});

interface RangeFieldsProps {
  ranges: Row[];
  /** Shown for information. They can't be routed. */
  defaultRoutes: string[];
  /** What the peer lets through. Other ranges are only blocked. */
  allowedIps: string[];
  /** The range that Krtek made up because the profile has none. */
  suggestedRange?: string;
  problemText: (row: Row) => string | undefined;
  disabled: boolean;
  onChange: (ranges: Row[]) => void;
}

/** "Routed ranges", on the review page and in their own editor. */
export function RangeFields({
  ranges,
  defaultRoutes,
  allowedIps,
  suggestedRange,
  problemText,
  disabled,
  onChange,
}: RangeFieldsProps) {
  const hint = React.useCallback(
    ({ text }: Row) => {
      if (rangesOutside([text], allowedIps).length > 0) {
        // New wording.
        return messages.pgettext(
          'wireguard-tunnel-feature',
          'Not in the Allowed IPs of the tunnel, so only blocked.',
        );
      }
      return suggestedRange !== undefined && text === suggestedRange
        ? messages.pgettext('wireguard-tunnel-feature', 'Suggested from your tunnel address')
        : undefined;
    },
    [allowedIps, suggestedRange],
  );

  return (
    <Section>
      <SectionHeading>
        {messages.pgettext('wireguard-tunnel-feature', 'Routed ranges')}
      </SectionHeading>
      {defaultRoutes.length > 0 && (
        <Group>
          {defaultRoutes.map((range) => (
            <StyledDefaultRoute key={range} data-testid="default-route">
              <MaterialIcon name="block" color={colors.ink} />
              <StyledTexts>
                <StyledRange>{range}</StyledRange>
                <StyledHelp>
                  {messages.pgettext(
                    'wireguard-tunnel-feature',
                    'From the profile. Default routes can’t be selected.',
                  )}
                </StyledHelp>
              </StyledTexts>
            </StyledDefaultRoute>
          ))}
        </Group>
      )}
      <RepeatedFields
        rows={ranges}
        onChange={onChange}
        label={messages.pgettext('wireguard-tunnel-feature', 'Routed range')}
        placeholder="192.168.1.0/24"
        addText={messages.pgettext('wireguard-tunnel-feature', 'Add range')}
        removeText={removeRangeText}
        problemText={problemText}
        hint={hint}
        disabled={disabled}
        data-testid="routed-range"
      />
    </Section>
  );
}

function removeRangeText(position: number): string {
  return sprintf(
    // TRANSLATORS: For screen readers. Available placeholders:
    // TRANSLATORS: %(position)d - which of the ranges in the list, counted from 1
    messages.pgettext('wireguard-tunnel-feature', 'Remove range %(position)d'),
    { position },
  );
}
