import React from 'react';
import styled from 'styled-components';

import { colors, krtekType } from '../foundations';
import { MaterialIcon, MaterialIconName } from './MaterialIcon';

export const ROW_HEIGHT = '56px';

const singleLine = {
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
} as const;

// The height is fixed and every text is cut to one line, so nothing that is shown in a row can move
// the rows below it.
const rowStyles = {
  display: 'flex',
  alignItems: 'center',
  gap: '10px',
  width: '100%',
  height: ROW_HEIGHT,
  padding: '4px 8px 4px 16px',
  textAlign: 'left',
  color: colors.ink,
} as const;

const StyledRowButton = styled.button({
  ...rowStyles,
  '&:not(:disabled):hover': {
    backgroundColor: colors.menuPanel,
  },
  '&:not(:disabled):active': {
    backgroundColor: colors.edge,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '-3px',
    borderRadius: '14px',
  },
});

// Dims what is in the row instead of the row itself, so the lines between rows stay the same.
const StyledRowContent = styled.span<{ $dimmed: boolean }>((props) => ({
  display: 'contents',
  '& > *': props.$dimmed ? { opacity: 0.36 } : {},
}));

// Next to a value the title gets the width it needs, and the value what is left.
const StyledTexts = styled.span<{ $besideValue: boolean }>((props) => ({
  display: 'flex',
  flexDirection: 'column',
  flex: props.$besideValue ? 'none' : 1,
  minWidth: 0,
  maxWidth: props.$besideValue ? '70%' : undefined,
}));

const StyledTitle = styled.span(krtekType.title, singleLine);

const StyledSubtitle = styled.span<{ $color: string }>(krtekType.text, singleLine, (props) => ({
  color: props.$color,
}));

const StyledValue = styled.span<{ $last: boolean; $color: string }>(
  krtekType.text,
  singleLine,
  (props) => ({
    flex: 1,
    minWidth: 0,
    maxWidth: '190px',
    marginLeft: 'auto',
    textAlign: 'right',
    color: props.$color,
    paddingRight: props.$last ? '8px' : 0,
  }),
);

interface RowContentProps {
  icon?: MaterialIconName;
  title: string;
  subtitle?: string;
  subtitleColor?: string;
  subtitleId?: string;
  dimmed?: boolean;
  besideValue?: boolean;
  children?: React.ReactNode;
}

export function RowContent({
  icon,
  title,
  subtitle,
  subtitleColor = colors.value,
  subtitleId,
  dimmed = false,
  besideValue = false,
  children,
}: RowContentProps) {
  return (
    <StyledRowContent $dimmed={dimmed}>
      {icon && <MaterialIcon name={icon} color={colors.hatYellow} />}
      <StyledTexts $besideValue={besideValue}>
        <StyledTitle data-testid="row-title">{title}</StyledTitle>
        {subtitle && (
          <StyledSubtitle id={subtitleId} $color={subtitleColor} data-testid="row-subtitle">
            {subtitle}
          </StyledSubtitle>
        )}
      </StyledTexts>
      {children}
    </StyledRowContent>
  );
}

// The drawing starts a third into the icon. A long title can use that space, a value keeps the gap.
const StyledChevron = styled(MaterialIcon)<{ $besideValue: boolean }>((props) => ({
  marginLeft: props.$besideValue ? 0 : '-6px',
}));

export interface ActionRowProps extends Pick<React.AriaAttributes, 'aria-label'> {
  icon?: MaterialIconName;
  title: string;
  subtitle?: string;
  value?: string;
  valueColor?: string;
  // Whether the row opens a page.
  opensPage?: boolean;
  // A row that doesn't apply right now is dimmed and does nothing. It is never removed.
  disabled?: boolean;
  onClick: () => void;
  'data-testid'?: string;
}

export function ActionRow({
  icon,
  title,
  subtitle,
  value,
  valueColor = colors.value,
  opensPage = false,
  disabled = false,
  onClick,
  ...props
}: ActionRowProps) {
  return (
    <StyledRowButton type="button" disabled={disabled} onClick={onClick} {...props}>
      <RowContent
        icon={icon}
        title={title}
        subtitle={subtitle}
        dimmed={disabled}
        besideValue={value !== undefined}>
        {value && (
          <StyledValue $last={!opensPage} $color={valueColor} data-testid="row-value">
            {value}
          </StyledValue>
        )}
        {opensPage && (
          <StyledChevron
            name="keyboard-arrow-right"
            color={colors.chevron}
            $besideValue={value !== undefined}
          />
        )}
      </RowContent>
    </StyledRowButton>
  );
}

const StyledValueRow = styled.div(rowStyles, {
  height: 'auto',
  minHeight: ROW_HEIGHT,
  justifyContent: 'space-between',
  padding: '6px 16px',
});

const StyledValueRowTitle = styled.span(krtekType.title, {
  flex: 'none',
  color: colors.value,
});

const StyledSelectableValue = styled.span(krtekType.text, {
  minWidth: 0,
  textAlign: 'right',
  overflowWrap: 'anywhere',
  userSelect: 'text',
  cursor: 'text',
});

interface ValueRowProps {
  title: string;
  // The row stays when there is no value.
  value?: string;
  'data-testid'?: string;
}

export function ValueRow({ title, value, 'data-testid': testId }: ValueRowProps) {
  return (
    <StyledValueRow>
      <StyledValueRowTitle>{title}</StyledValueRowTitle>
      <StyledSelectableValue data-testid={testId}>{value}</StyledSelectableValue>
    </StyledValueRow>
  );
}

export { StyledRowButton as RowButton };
