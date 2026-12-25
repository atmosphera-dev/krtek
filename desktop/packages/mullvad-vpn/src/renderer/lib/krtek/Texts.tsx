import styled from 'styled-components';

import { colors, krtekType } from '../foundations';

// The heading of a section on a page.
export const SectionHeading = styled.h2(krtekType.heading, {
  paddingLeft: '4px',
  color: colors.ink,
});

// The heading where Android uses the normal font.
export const PlainHeading = styled.h2(krtekType.title, {
  color: colors.ink,
});

export type NoteColor = 'value' | 'ink' | 'nosePink';

// Explains what is above it.
export const Note = styled.p<{ $color?: NoteColor }>(krtekType.text, ({ $color = 'value' }) => ({
  color: colors[$color],
  overflowWrap: 'anywhere',
}));

// What belongs together on a page.
export const Section = styled.section({
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
  minWidth: 0,
});
