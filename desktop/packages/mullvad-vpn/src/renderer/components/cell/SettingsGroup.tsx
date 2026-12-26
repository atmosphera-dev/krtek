import React from 'react';
import styled from 'styled-components';

import { LabelTinySemiBold } from '../../lib/components';
import { FlexRow } from '../../lib/components/flex-row';
import { Info } from '../info';

const StyledContainer = styled.div({
  marginBottom: '24px',
});

export const StyledSettingsGroup = styled.div({});

interface SettingsGroupProps {
  title?: string;
  infoMessage?: string | Array<string>;
}

export function SettingsGroup({
  title,
  infoMessage,
  children,
}: React.PropsWithChildren<SettingsGroupProps>) {
  return (
    <StyledContainer>
      {title !== undefined && (
        <FlexRow gap="small" margin={{ left: 'medium', bottom: 'small' }}>
          <LabelTinySemiBold color="whiteAlpha60">{title}</LabelTinySemiBold>
          {infoMessage !== undefined && (
            <Info>
              <Info.Button size="small" />
              <Info.Dialog>
                {infoMessage instanceof Array ? (
                  infoMessage.map((message, index) => (
                    <Info.Dialog.Text key={index}>{message}</Info.Dialog.Text>
                  ))
                ) : (
                  <Info.Dialog.Text>{infoMessage}</Info.Dialog.Text>
                )}
              </Info.Dialog>
            </Info>
          )}
        </FlexRow>
      )}
      <StyledSettingsGroup>{children}</StyledSettingsGroup>
    </StyledContainer>
  );
}
