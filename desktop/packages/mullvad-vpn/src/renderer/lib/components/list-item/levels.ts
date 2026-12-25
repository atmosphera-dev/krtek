import { colors, spacings } from '../../foundations';

// The rows of a group have the look of the Android app: an outline around the group and hairlines
// between its rows. What belongs to a row, like the options of a setting, is filled instead, with a
// gap between the rows.
export const levels = {
  0: {
    background: colors.panel,
    hover: colors.menuPanel,
    divider: colors.edge,
    gap: '-1px',
    indent: spacings.medium,
  },
  1: {
    background: colors.edge,
    hover: colors.whiteOnBlue10,
    divider: colors.black,
    gap: '1px',
    indent: '32px',
  },
  2: {
    background: colors.menuPanel,
    hover: colors.whiteOnBlue10,
    divider: colors.black,
    gap: '1px',
    indent: '48px',
  },
  3: {
    background: colors.panel,
    hover: colors.whiteOnBlue10,
    divider: colors.black,
    gap: '1px',
    indent: '64px',
  },
} as const;
