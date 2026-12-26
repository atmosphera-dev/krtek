import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { Dot } from '../../../lib/components/dot';
import { colors } from '../../../lib/foundations';
import { MaterialIcon } from '../../../lib/krtek';
import { useSelector } from '../../../redux/store';
import { useOpenFromShell } from '../hooks';

const StyledGear = styled.button({
  position: 'relative',
  flex: 'none',
  marginLeft: '-2px',
  color: colors.ink,
  borderRadius: '50%',
  '&:hover': {
    color: colors.hatYellow,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '2px',
  },
});

const StyledDot = styled(Dot)({
  position: 'absolute',
  top: 0,
  right: 0,
});

export function SettingsGear() {
  const openSettings = useOpenFromShell(RoutePath.settings);
  const suggestedUpgrade = useSelector((state) => state.version.suggestedUpgrade);

  return (
    <StyledGear
      type="button"
      onClick={openSettings}
      aria-label={messages.gettext('Settings')}
      data-testid="settings-button">
      <MaterialIcon name="settings" size={28} />
      {suggestedUpgrade && <StyledDot variant="warning" size="tiny" />}
    </StyledGear>
  );
}
