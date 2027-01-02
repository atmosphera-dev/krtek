import styled from 'styled-components';

import { colors, krtekType } from '../../../lib/foundations';
import { useSelector } from '../../../redux/store';
import { useHomeState } from '../hooks';
import {
  getConnectionNames,
  getConnectionNamesLabel,
  getHeadline,
  getInternetLocation,
  getMascot,
  getStatusColor,
  getStatusLabel,
} from '../utils';
import { Mascot } from './Mascot';
import { NoticeSlot } from './NoticeSlot';

// Only the mole gives way in a small window. Everything below it has a fixed height, whether there
// is something to show or not.
const StyledHero = styled.div({
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  justifyContent: 'center',
  flex: 1,
  minHeight: 0,
  textAlign: 'center',
});

const line = {
  flex: 'none',
  maxWidth: '100%',
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
} as const;

// Longer texts than this get a smaller font, so that they fit.
const LONG_WORD = 14;

const StyledHeadline = styled.span<{ $color: string; $long: boolean }>(
  krtekType.status,
  line,
  (props) => ({
    height: '44px',
    marginTop: '4px',
    fontSize: props.$long ? 'var(--shell-long-headline-size)' : krtekType.status.fontSize,
    color: props.$color,
  }),
);

const StyledSubtitle = styled.span(krtekType.body, line, {
  height: '22px',
  color: colors.value,
});

export function Hero() {
  const { known, mullvad, wireGuard, unprotected } = useHomeState();
  const country = useSelector((state) => state.connection.country);
  const city = useSelector((state) => state.connection.city);

  const headline = getHeadline(mullvad, wireGuard, unprotected);
  const headlineLabel = known ? getStatusLabel(headline) : '';
  const names = getConnectionNames(mullvad, wireGuard);
  const subtitle = names ? getConnectionNamesLabel(names) : getInternetLocation(country, city);

  return (
    <StyledHero>
      <Mascot
        state={known ? getMascot(mullvad, wireGuard) : getMascot('disconnected', 'disconnected')}
      />
      <StyledHeadline
        role="status"
        aria-live="polite"
        $color={getStatusColor(headline)}
        $long={headlineLabel.length > LONG_WORD}
        data-testid="headline">
        {headlineLabel}
      </StyledHeadline>
      <StyledSubtitle data-testid="headline-subtitle">{known && subtitle}</StyledSubtitle>
      <NoticeSlot />
    </StyledHero>
  );
}
