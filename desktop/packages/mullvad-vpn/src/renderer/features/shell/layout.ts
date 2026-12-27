import { css } from 'styled-components';

// The sizes of the window's two columns. Everything that has to stay in place takes its height from
// here and never from its content.
//
// Both columns grow together from the smallest window to the size it opens at. After that only the
// right one grows, up to 480, and the rest of the space goes around the pair.
export const shellColumns = 'minmax(276px, 344px) minmax(364px, 480px)';

// Below this size the paddings and the heights of the left column's slots are smaller.
const compactWindow = '(max-width: 719.98px), (max-height: 559.98px)';

export const shellVariables = css`
  --shell-title-bar-height: 64px;
  --shell-bottom-bar-height: 68px;
  --shell-notice-height: 172px;
  --shell-notice-padding: 6px;
  --shell-side-padding: 24px;
  --shell-main-padding: 16px 24px 16px 8px;
  --page-margin-left: 8px;
  --page-margin-right: 24px;
  --shell-long-headline-size: 26px;
  --shell-gear-gap: 14px;
  --shell-account-gap: 7px;
  --shell-account-font-size: 14px;
  --shell-notice-title-size: 14px;
  --shell-notice-text-size: 13px;
  --shell-notice-text-line: 18px;
  --shell-notice-icon-display: block;

  @media ${compactWindow} {
    --shell-title-bar-height: 52px;
    --shell-bottom-bar-height: 52px;
    --shell-notice-height: 164px;
    --shell-notice-padding: 2px;
    --shell-side-padding: 14px;
    --shell-main-padding: 8px 16px 8px 4px;
    --page-margin-left: 4px;
    --page-margin-right: 16px;
    --shell-long-headline-size: 22px;
    --shell-gear-gap: 8px;
    --shell-account-gap: 6px;
    --shell-account-font-size: 13px;
    --shell-notice-title-size: 13px;
    --shell-notice-text-size: 12.5px;
    --shell-notice-text-line: 17px;
    --shell-notice-icon-display: none;
  }
`;
