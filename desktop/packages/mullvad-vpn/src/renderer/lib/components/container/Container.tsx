import styled, { css } from 'styled-components';

import { Spacings, spacings } from '../../foundations';
import { Flex, FlexProps } from '../flex';

type HorizontalMargin = Extract<Spacings, 'small' | 'medium' | 'large'>;

export type ContainerProps = FlexProps & {
  horizontalMargin: HorizontalMargin;
};

// The margins of a page are not the same on both sides: the status column on the left has a padding of
// its own, and on the right there is room for the scrollbar. `View` sets them, outside of a view and
// in another container they are the same.
export const StyledContainer = styled(Flex)<{ $horizontalMargin: string; $page: boolean }>`
  ${({ $horizontalMargin, $page }) => css`
    margin-left: ${$page ? `var(--page-margin-left, ${$horizontalMargin})` : $horizontalMargin};
    margin-right: ${$page ? `var(--page-margin-right, ${$horizontalMargin})` : $horizontalMargin};

    > * {
      --page-margin-left: initial;
      --page-margin-right: initial;
    }
  `}
`;

export function Container({ horizontalMargin, ...props }: ContainerProps) {
  const spacing = spacings[horizontalMargin];
  return (
    <StyledContainer
      $horizontalMargin={spacing}
      $page={horizontalMargin !== 'small'}
      {...props}
    />
  );
}
