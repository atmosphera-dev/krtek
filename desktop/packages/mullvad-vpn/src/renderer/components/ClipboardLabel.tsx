import styled from 'styled-components';

import { messages } from '../../shared/gettext';
import { Flex, Icon, IconButton } from '../lib/components';
import { useCopyToClipboard } from '../lib/hooks';
import { useBoolean } from '../lib/utility-hooks';

interface IProps extends React.HTMLAttributes<HTMLElement> {
  value: string;
  displayValue?: string;
  obscureValue?: boolean;
  message?: string;
}

const StyledLabelContainer = styled.div({
  display: 'flex',
  flex: 1,
  height: '19px',
  alignItems: 'center',
});

const StyledLabel = styled.span({
  flex: 1,
});

export default function ClipboardLabel(props: IProps) {
  const { value, obscureValue, displayValue, message, ...otherProps } = props;

  const [obscured, , , toggleObscured] = useBoolean(obscureValue ?? true);
  const { copied, copy } = useCopyToClipboard(value);

  return (
    <StyledLabelContainer>
      <StyledLabel aria-hidden={obscured} {...otherProps}>
        {obscured ? '●●●● ●●●● ●●●● ●●●●' : (displayValue ?? value)}
      </StyledLabel>
      <Flex gap="medium">
        {obscureValue !== false && (
          <IconButton
            onClick={toggleObscured}
            aria-label={
              obscured
                ? // This line is here to prevent the following one to be moved up here by prettier
                  // TRANSLATORS: Provided to accessibility tools such as screenreaders to describe
                  // TRANSLATORS: the button which unobscures the account number.
                  messages.pgettext('accessibility', 'Show account number')
                : // This line is here to prevent the following one to be moved up here by prettier
                  // TRANSLATORS: Provided to accessibility tools such as screenreaders to describe
                  // TRANSLATORS: the button which obscures the account number.
                  messages.pgettext('accessibility', 'Hide account number')
            }>
            {obscured ? <IconButton.Icon icon="show" /> : <IconButton.Icon icon="hide" />}
          </IconButton>
        )}
        {copied ? (
          <Icon icon="checkmark" color="green"></Icon>
        ) : (
          <IconButton
            onClick={copy}
            aria-label={
              // TRANSLATORS: Provided to accessibility tools such as screenreaders to describe a button
              // TRANSLATORS: which copies the account number to the clipboard.
              messages.pgettext('accessibility', 'Copy account number')
            }>
            <IconButton.Icon icon={'copy'} />
          </IconButton>
        )}
      </Flex>
    </StyledLabelContainer>
  );
}
