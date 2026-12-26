import styled from 'styled-components';

import { IApplication } from '../../../../../../shared/application-types';
import { Spinner } from '../../../../../lib/components';
import { colors, krtekRadius, krtekType, spacings } from '../../../../../lib/foundations';
import { CellButton, PanelGroup } from '../../../../cell';
import { measurements } from '../../../../common-styles';
import List from '../../../../List';
import { applicationGetKey } from './utils';

export const StyledSpinnerRow = styled(CellButton)({
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  padding: `${spacings.small} 0`,
  marginBottom: measurements.rowVerticalMargin,
  borderRadius: krtekRadius.group,
  background: colors.panel,
});

// Has room for one application, so that the first one that is added doesn't move what is below.
const StyledPanelGroup = styled(PanelGroup)<{ $reserveRow: boolean }>((props) => ({
  minHeight: props.$reserveRow ? `calc(${measurements.rowMinHeight} + 2px)` : undefined,
  justifyContent: 'center',
}));

const StyledEmptyText = styled.span(krtekType.text, {
  padding: '0 16px',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
  color: colors.value,
});

export type ApplicationListProps<T extends IApplication> = {
  applications: T[] | undefined;
  rowRenderer: (application: T) => React.ReactElement;
  // Shown instead of the first application. The list disappears without it when it is empty.
  emptyText?: React.ReactNode;
  'data-testid'?: string;
};

export function ApplicationList<T extends IApplication>({
  applications,
  rowRenderer,
  emptyText,
  ...props
}: ApplicationListProps<T>) {
  if (applications == undefined) {
    return (
      <StyledSpinnerRow>
        <Spinner size="big" />
      </StyledSpinnerRow>
    );
  } else {
    const items = applications.slice().sort((a, b) => a.name.localeCompare(b.name));

    return (
      <StyledPanelGroup $reserveRow={emptyText !== undefined} data-testid={props['data-testid']}>
        {items.length === 0 && emptyText && <StyledEmptyText>{emptyText}</StyledEmptyText>}
        <List items={items} getKey={applicationGetKey}>
          {rowRenderer}
        </List>
      </StyledPanelGroup>
    );
  }
}
