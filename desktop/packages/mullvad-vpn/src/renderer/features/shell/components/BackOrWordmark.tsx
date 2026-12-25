import React from 'react';
import { useLocation } from 'react-router';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { CurrentBackActionContext } from '../../../components/keyboard-navigation';
import { colors, krtekType } from '../../../lib/foundations';
import { MaterialIcon } from '../../../lib/krtek';
import { hasBackButton } from '../utils';

const StyledTitleBar = styled.div({
  display: 'flex',
  alignItems: 'center',
  flex: 'none',
  height: 'var(--shell-title-bar-height)',
});

const StyledWordmark = styled.h1(krtekType.wordmark, {
  color: colors.hatYellow,
});

const StyledBackButton = styled.button({
  flex: 'none',
  marginLeft: '-3px',
  color: colors.ink,
  borderRadius: '4px',
  '&:hover': {
    color: colors.hatYellow,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '4px',
  },
});

export function BackOrWordmark() {
  const { pathname } = useLocation();
  const backAction = React.useContext(CurrentBackActionContext);

  return (
    <StyledTitleBar>
      {hasBackButton(pathname) ? (
        <StyledBackButton
          type="button"
          aria-label={messages.gettext('Back')}
          onClick={backAction}
          data-testid="back-button">
          <MaterialIcon name="arrow-back" size={26} />
        </StyledBackButton>
      ) : (
        // The name of the app is the same in every language.
        <StyledWordmark data-testid="wordmark">Krtek</StyledWordmark>
      )}
    </StyledTitleBar>
  );
}
