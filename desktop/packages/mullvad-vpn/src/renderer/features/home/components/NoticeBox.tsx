import React from 'react';
import styled, { css, keyframes } from 'styled-components';

import { NOTIFICATION_AREA_ID } from '../../../components/NotificationBanner';
import { colors, krtekRadius, krtekType } from '../../../lib/foundations';
import { TextButton } from '../../../lib/krtek';

const StyledBox = styled.div<{ $borderColor: string }>((props) => ({
  marginTop: '4px',
  overflow: 'hidden',
  textAlign: 'left',
  border: `1px solid ${props.$borderColor}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
}));

const StyledContent = styled.div({
  display: 'flex',
  gap: '10px',
  padding: '11px 12px 11px 13px',
});

const StyledIcon = styled.span({
  display: 'var(--shell-notice-icon-display)',
  flex: 'none',
});

const StyledTexts = styled.div({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  minWidth: 0,
});

export const noticeTextStyles = {
  display: '-webkit-box',
  WebkitBoxOrient: 'vertical',
  overflow: 'hidden',
  color: colors.value,
} as const;

const StyledTitle = styled.span<{ $maxLines: number }>(
  krtekType.noticeTitle,
  noticeTextStyles,
  (props) => ({
    fontSize: 'var(--shell-notice-title-size)',
    color: colors.ink,
    WebkitLineClamp: props.$maxLines,
  }),
);

const StyledText = styled.span<{ $maxLines: number }>(
  krtekType.noticeText,
  noticeTextStyles,
  (props) => ({
    fontSize: 'var(--shell-notice-text-size)',
    lineHeight: 'var(--shell-notice-text-line)',
    WebkitLineClamp: props.$maxLines,
  }),
);

const StyledAction = styled(TextButton)({
  marginTop: '8px',
});

const slide = keyframes`
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(238%);
  }
`;

const StyledTrack = styled.div({
  height: '4px',
  overflow: 'hidden',
  backgroundColor: colors.nosePinkAlpha12,
});

const StyledBar = styled.div`
  ${css`
    width: 42%;
    height: 100%;
    background-color: ${colors.nosePink};
    animation: ${slide} 1.6s ease-in-out infinite;

    @media (prefers-reduced-motion: reduce) {
      animation: none;
      margin-left: 29%;
    }
  `}
`;

interface NoticeBoxProps {
  icon: React.ReactNode;
  borderColor?: string;
  title: string;
  titleTestId?: string;
  titleMaxLines?: number;
  children?: React.ReactNode;
  maxLines?: number;
  // Shown next to the text, for actions that are an icon.
  sideAction?: React.ReactNode;
  action?: { label: string; onClick: () => void; disabled?: boolean };
  inProgress?: boolean;
}

export function NoticeBox({
  icon,
  borderColor = colors.nosePinkAlpha30,
  title,
  titleTestId,
  titleMaxLines = 1,
  children,
  maxLines = 4,
  sideAction,
  action,
  inProgress = false,
}: NoticeBoxProps) {
  return (
    <StyledBox $borderColor={borderColor} data-testid="notice-box">
      <StyledContent>
        <StyledIcon>{icon}</StyledIcon>
        <StyledTexts id={NOTIFICATION_AREA_ID}>
          <StyledTitle $maxLines={titleMaxLines} data-testid={titleTestId}>
            {title}
          </StyledTitle>
          {children && (
            <StyledText $maxLines={maxLines} data-testid="notice-text">
              {children}
            </StyledText>
          )}
          {action && (
            <StyledAction type="button" onClick={action.onClick} disabled={action.disabled}>
              {action.label}
            </StyledAction>
          )}
        </StyledTexts>
        {sideAction}
      </StyledContent>
      {inProgress && (
        <StyledTrack data-testid="notice-progress">
          <StyledBar />
        </StyledTrack>
      )}
    </StyledBox>
  );
}
