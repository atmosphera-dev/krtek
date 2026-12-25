import React from 'react';
import styled from 'styled-components';

const StyledTexts = styled.span({
  display: 'grid',
});

const StyledText = styled.span<{ $shown: boolean }>((props) => ({
  gridArea: '1 / 1',
  visibility: props.$shown ? 'visible' : 'hidden',
}));

export interface SteadyTextProps {
  // Every text that can be in this place.
  texts: React.ReactNode[];
  // Which of them is shown. With -1 there is only the space for them.
  shown: number;
}

// A text that changes with the state of the app. It always has the height of the longest text, in
// every language and at every width, so what is below it stays in place when it changes.
export function SteadyText({ texts, shown }: SteadyTextProps) {
  return (
    <StyledTexts>
      {texts.map((text, index) => (
        <StyledText key={index} $shown={index === shown}>
          {text}
        </StyledText>
      ))}
    </StyledTexts>
  );
}
