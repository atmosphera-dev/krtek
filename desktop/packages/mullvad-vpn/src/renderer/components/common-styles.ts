import React from 'react';

import { colors, FontFamilies, spacings } from '../lib/foundations';

export const openSans: React.CSSProperties = {
  fontFamily: FontFamilies.openSans,
};

export const sourceSansPro: React.CSSProperties = {
  fontFamily: FontFamilies.sourceSansPro,
};

export const tinyText = {
  ...openSans,
  fontSize: '12px',
  fontWeight: 600,
  lineHeight: '18px',
};

export const smallText = {
  ...openSans,
  fontSize: '14px',
  fontWeight: 600,
  lineHeight: '20px',
  color: colors.whiteAlpha80,
};

export const smallNormalText = {
  ...smallText,
  fontWeight: 'normal',
};

export const normalText = {
  ...openSans,
  fontSize: '15px',
  lineHeight: '18px',
};

export const largeText = {
  ...sourceSansPro,
  fontWeight: 600,
  fontSize: '18px',
  lineHeight: '24px',
};

export const buttonText = {
  ...largeText,
  color: colors.white,
};

export const bigText = {
  fontFamily: FontFamilies.display,
  fontSize: '24px',
  fontWeight: 600,
  lineHeight: '28px',
};

export const hugeText = {
  fontFamily: FontFamilies.display,
  fontSize: '32px',
  fontWeight: 600,
  lineHeight: '34px',
  color: colors.white,
};

export const measurements = {
  rowMinHeight: '48px',
  horizontalViewMargin: spacings.medium,
  verticalViewMargin: spacings.large,
  rowVerticalMargin: spacings.large,
  buttonVerticalMargin: spacings.medium,
};
