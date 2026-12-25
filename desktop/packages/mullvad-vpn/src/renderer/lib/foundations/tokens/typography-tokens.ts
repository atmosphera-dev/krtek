import { krtekFonts } from './krtek-tokens';

export const FontFamilyTokens = {
  openSans: krtekFonts.body,
  sourceSansPro: krtekFonts.body,
  display: krtekFonts.display,
} as const;

export enum FontWeightTokens {
  regular = 400,
  semiBold = 600,
  bold = 700,
}

// Android's sizes: 26 and 23 for titles, 16 for what a row or a button is called, 14 for all other
// text and 12 for the smallest labels.
export const FontSizeTokens = {
  big: '26px',
  large: '23px',
  medium: '16px',
  small: '14px',
  tiny: '14px',
  mini: '12px',
} as const;

export const LineHeightTokens = {
  big: '32px',
  large: '30px',
  medium: '22px',
  small: '20px',
  tiny: '20px',
  mini: '16px',
} as const;
