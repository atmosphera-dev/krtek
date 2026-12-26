import * as React from 'react';
import styled from 'styled-components';

import { Flex, LabelTinySemiBold, TitleBig } from '../lib/components';

// The title is in the bar above the page, which no longer waits for the page to scroll. This keeps the
// views as they are until they get their new layout.
export const HeaderTitle = styled(TitleBig)({
  display: 'none',
});

export const HeaderSubTitle = styled(LabelTinySemiBold).attrs({
  color: 'whiteAlpha60',
})({});

interface SettingsHeaderProps {
  children?: React.ReactNode;
  className?: string;
}

function SettingsHeader(props: SettingsHeaderProps, forwardRef: React.Ref<HTMLDivElement>) {
  return (
    <Flex
      ref={forwardRef}
      flexDirection="column"
      gap="small"
      margin={{ horizontal: 'medium', bottom: 'medium' }}
      className={props.className}>
      {props.children}
    </Flex>
  );
}

export default React.forwardRef(SettingsHeader);
