import React from 'react';

import { messages } from '../../../../shared/gettext';
import { ToolRouteKind } from '../../../../shared/private-networks/types';
import { colors } from '../../../lib/foundations';
import { Group, Section, SectionHeading } from '../../../lib/krtek';
import { routeIcon } from '../utils/route-icon';
import { Detail } from '../utils/texts';
import { ToolLine, ToolRow } from './ToolRow';

export interface RouteEntry {
  kind: ToolRouteKind;
  title: string;
  /** Only when IPv4 and IPv6 went different ways. */
  familyText?: string;
  details: Detail[];
  /** Only for DNS. */
  server?: { text: string; known: boolean };
}

export interface RouteSectionProps {
  routes: RouteEntry[];
  finding: boolean;
  // Takes the place of the route while there is none.
  unavailableText?: string;
}

/** Android's ToolRouteSection.kt: which way it went, or why it went nowhere. */
export function RouteSection({ routes, finding, unavailableText }: RouteSectionProps) {
  return (
    <Section role="status" aria-live="polite" data-testid="tool-route">
      <SectionHeading>{messages.pgettext('tools-feature', 'Route out of device')}</SectionHeading>
      <Group>
        {routes.length === 0 && (
          <ToolRow
            title={
              unavailableText ??
              (finding
                ? messages.pgettext('tools-feature', 'Finding route...')
                : messages.pgettext('tools-feature', 'No probe yet'))
            }
          />
        )}
        {routes.map((route, index) => (
          <React.Fragment key={index}>
            <ToolRow
              icon={routeIcon(route.kind)}
              iconColor={route.kind === 'blocked' ? colors.nosePink : colors.hatYellow}
              title={route.title}
              data-testid="tool-route-row">
              {route.familyText && <ToolLine>{route.familyText}</ToolLine>}
              {route.details.map(({ text, error }) => (
                <ToolLine key={text} tone={error ? 'error' : 'normal'}>
                  {text}
                </ToolLine>
              ))}
            </ToolRow>
            {route.server && (
              <ToolRow title={messages.pgettext('tools-feature', 'DNS server used')}>
                <ToolLine tone={route.server.known ? 'value' : 'normal'}>
                  {route.server.text}
                </ToolLine>
              </ToolRow>
            )}
          </React.Fragment>
        ))}
      </Group>
    </Section>
  );
}
