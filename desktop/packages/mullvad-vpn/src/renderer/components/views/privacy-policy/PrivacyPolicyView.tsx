import React from 'react';
import styled from 'styled-components';

import { urls } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { useAppContext } from '../../../context';
import { Page } from '../../../features/shell';
import { colors, krtekType } from '../../../lib/foundations';
import { TextAction } from '../../../lib/krtek';
import { getPrivacyPolicyParagraphs } from './privacy-policy-text';

const StyledText = styled.div(krtekType.body, {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
  padding: '0 4px',
  color: colors.ink,
  userSelect: 'text',
});

const StyledLinks = styled.div({
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'flex-start',
  gap: '8px',
  // Lines the texts up with the policy.
  marginLeft: '-8px',
});

export function PrivacyPolicyView() {
  const { openUrl } = useAppContext();
  const openRepository = React.useCallback(() => openUrl(urls.repository), [openUrl]);
  const openMullvadPolicy = React.useCallback(() => openUrl(urls.privacyPolicy), [openUrl]);
  const opensExternally = messages.pgettext('accessibility', 'Opens externally');

  return (
    <Page title={messages.gettext('Privacy policy')}>
      <StyledText data-testid="privacy-policy">
        {getPrivacyPolicyParagraphs().map((paragraph) => (
          <p key={paragraph}>{paragraph}</p>
        ))}
      </StyledText>
      <StyledLinks>
        <TextAction onClick={openRepository} aria-description={opensExternally}>
          {
            // TRANSLATORS: Link to the source code of the app.
            messages.pgettext('privacy-policy-view', 'Krtek on GitHub')
          }
        </TextAction>
        <TextAction onClick={openMullvadPolicy} aria-description={opensExternally}>
          {messages.pgettext('privacy-policy-view', 'Mullvad’s privacy policy')}
        </TextAction>
      </StyledLinks>
    </Page>
  );
}
