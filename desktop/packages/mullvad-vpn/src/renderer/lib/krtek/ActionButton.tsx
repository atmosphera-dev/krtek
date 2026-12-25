import styled, { css } from 'styled-components';

import { colors, krtekType } from '../foundations';

export type ActionButtonVariant = 'main' | 'secondary' | 'cancel' | 'destructive';

const variants: Record<ActionButtonVariant, ReturnType<typeof css>> = {
  main: css`
    background-color: ${colors.hatYellow};
    color: ${colors.black};

    &:not(:disabled):hover {
      background-color: ${colors.green80};
    }
  `,
  secondary: css`
    background-color: ${colors.edge};
    color: ${colors.ink};

    &:not(:disabled):hover {
      background-color: ${colors.menuEdge};
    }
  `,
  cancel: css`
    border: 1px solid ${colors.controlOutline};
    color: ${colors.ink};

    &:not(:disabled):hover {
      background-color: ${colors.menuPanel};
    }
  `,
  destructive: css`
    background-color: ${colors.nosePink};
    color: ${colors.black};

    &:not(:disabled):hover {
      background-color: ${colors.red80};
    }
  `,
};

// Android's large button, for the footer of an editor, for dialogs and between groups.
export const ActionButton = styled.button.attrs({ type: 'button' })<{
  $variant: ActionButtonVariant;
}>`
  flex: none;
  min-width: 0;
  min-height: 44px;
  padding: 6px 16px;
  border-radius: 24px;
  font-family: ${krtekType.title.fontFamily};
  font-weight: ${krtekType.title.fontWeight};
  font-size: ${krtekType.title.fontSize};
  line-height: ${krtekType.title.lineHeight};
  text-align: center;

  ${({ $variant }) => variants[$variant]}

  &:disabled {
    background-color: ${colors.edge};
    color: ${colors.value};
  }

  &:focus-visible {
    outline: 2px solid ${colors.ink};
    outline-offset: 2px;
  }
`;

// Two buttons of the same width. The one that changes nothing is on the left.
export const ActionButtonPair = styled.div({
  display: 'flex',
  gap: '12px',
  [`${ActionButton}`]: {
    flex: '1 1 0',
  },
});
