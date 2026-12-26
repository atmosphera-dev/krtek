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

export enum FontSizeTokens {
  big = '32px',
  large = '24px',
  medium = '18px',
  small = '14px',
  tiny = '12px',
  mini = '10px',
}

export enum LineHeightTokens {
  big = '34px',
  large = '28px',
  medium = '24px',
  small = '20px',
  tiny = '18px',
  mini = '15px',
}
