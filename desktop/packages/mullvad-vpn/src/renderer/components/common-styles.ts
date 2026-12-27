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
  fontSize: '14px',
  fontWeight: 400,
  lineHeight: '20px',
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
  fontSize: '16px',
  lineHeight: '22px',
};

export const largeText = {
  ...sourceSansPro,
  fontWeight: 600,
  fontSize: '16px',
  lineHeight: '22px',
};

export const buttonText = {
  ...largeText,
  color: colors.white,
};

export const bigText = {
  fontFamily: FontFamilies.display,
  fontSize: '23px',
  fontWeight: 600,
  lineHeight: '30px',
};

export const hugeText = {
  fontFamily: FontFamilies.display,
  fontSize: '26px',
  fontWeight: 600,
  lineHeight: '32px',
  color: colors.white,
};

export const measurements = {
  rowMinHeight: '56px',
  horizontalViewMargin: spacings.medium,
  verticalViewMargin: spacings.large,
  rowVerticalMargin: spacings.large,
  buttonVerticalMargin: spacings.medium,
};
