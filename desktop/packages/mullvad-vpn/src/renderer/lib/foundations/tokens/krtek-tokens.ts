// The colors, type and shapes of the Android app: PaletteTokens.kt, AppAccent.kt, Type.kt and
// Shape.kt. One CSS pixel is one dp or sp.
export const krtekPalette = {
  panel: 'rgb(20, 18, 15)',
  edge: 'rgb(34, 31, 27)',
  menuPanel: 'rgb(28, 25, 21)',
  menuEdge: 'rgb(58, 52, 44)',
  hatYellow: 'rgb(243, 193, 46)',
  nosePink: 'rgb(242, 167, 154)',
  nosePinkAlpha30: 'rgba(242, 167, 154, 0.3)',
  nosePinkAlpha12: 'rgba(242, 167, 154, 0.12)',
  grassGreen: 'rgb(110, 194, 68)',
  ink: 'rgb(245, 239, 230)',
  value: 'rgb(165, 155, 143)',
  chevron: 'rgb(110, 101, 91)',
  controlOutline: 'rgb(84, 76, 64)',
  scrim: 'rgba(0, 0, 0, 0.67)',
} as const;

const body = '"Atkinson Hyperlegible Next", "Open Sans", "Noto Sans Myanmar", "Noto Sans Thai"';
const display = `"Fraunces", ${body}`;

export const krtekFonts = {
  body: `${body}, sans-serif`,
  display: `${display}, serif`,
} as const;

const textStyle = (fontFamily: string, fontWeight: number, size: number, lineHeight: number) =>
  ({
    fontFamily,
    fontWeight,
    fontSize: `${size}px`,
    lineHeight: `${lineHeight}px`,
  }) as const;

export const krtekType = {
  status: textStyle(krtekFonts.display, 600, 36, 44),
  wordmark: textStyle(krtekFonts.display, 600, 26, 32),
  pageTitle: textStyle(krtekFonts.display, 600, 23, 30),
  heading: textStyle(krtekFonts.display, 600, 17, 24),
  title: textStyle(krtekFonts.body, 600, 16, 22),
  body: textStyle(krtekFonts.body, 400, 16, 22),
  text: textStyle(krtekFonts.body, 400, 14, 20),
  noticeTitle: textStyle(krtekFonts.body, 600, 14, 20),
  noticeText: textStyle(krtekFonts.body, 400, 13, 18),
} as const;

export const krtekRadius = {
  group: '16px',
  pill: '18px',
} as const;
