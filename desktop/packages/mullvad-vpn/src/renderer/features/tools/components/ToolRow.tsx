import styled from 'styled-components';

import { colors, krtekType } from '../../../lib/foundations';
import { MaterialIcon, MaterialIconName } from '../../../lib/krtek';

const StyledRow = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '10px',
  minHeight: '56px',
  padding: '6px 8px 6px 16px',
});

const StyledTexts = styled.div({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  minWidth: 0,
  overflowWrap: 'anywhere',
});

const StyledTitle = styled.span(krtekType.title, {
  fontWeight: 700,
  color: colors.ink,
});

export type ToolTone = 'normal' | 'error' | 'value';

const toneColors = {
  normal: colors.value,
  error: colors.nosePink,
  value: colors.ink,
};

const StyledLine = styled.span<{ $tone: ToolTone }>(krtekType.text, (props) => ({
  color: toneColors[props.$tone],
  // Values are there to be copied.
  ...(props.$tone === 'value' ? { userSelect: 'text', cursor: 'text' } : {}),
}));

interface ToolLineProps {
  tone?: ToolTone;
  children: React.ReactNode;
  'data-testid'?: string;
}

export function ToolLine({ tone = 'normal', ...props }: ToolLineProps) {
  return <StyledLine $tone={tone} {...props} />;
}

export interface ToolRowProps {
  icon?: MaterialIconName;
  iconColor?: string;
  title: string;
  children?: React.ReactNode;
  'data-testid'?: string;
}

export function ToolRow({
  icon,
  iconColor = colors.hatYellow,
  title,
  children,
  'data-testid': testId,
}: ToolRowProps) {
  return (
    <StyledRow data-testid={testId}>
      {icon && <MaterialIcon name={icon} color={iconColor} />}
      <StyledTexts>
        <StyledTitle data-testid="tool-row-title">{title}</StyledTitle>
        {children}
      </StyledTexts>
    </StyledRow>
  );
}
