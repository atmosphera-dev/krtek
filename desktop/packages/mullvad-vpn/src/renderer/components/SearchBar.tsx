import { useCallback } from 'react';
import styled from 'styled-components';

import { messages } from '../../shared/gettext';
import { useFocusReferenceBeforePaint } from '../hooks';
import { Icon, IconButton } from '../lib/components';
import { colors } from '../lib/foundations';
import { useStyledRef } from '../lib/utility-hooks';
import { normalText } from './common-styles';

export const StyledSearchContainer = styled.div({
  position: 'relative',
  display: 'flex',
});

export const StyledSearchInput = styled.input.attrs({ type: 'text' })({
  ...normalText,
  flex: 1,
  border: `1px solid ${colors.edge}`,
  borderRadius: '16px',
  height: '48px',
  padding: '9px 42px',
  margin: 0,
  lineHeight: '24px',
  color: colors.white,
  backgroundColor: colors.panel,
  '&&::placeholder': {
    color: colors.whiteOnDarkBlue60,
  },
  '&&:focus': {
    outline: `2px solid ${colors.hatYellow}`,
    outlineOffset: '-2px',
  },
  '&&:disabled': {
    '&&::placeholder': {
      color: colors.whiteAlpha20,
    },
  },
});

export const StyledClearButton = styled(IconButton)({
  position: 'absolute',
  top: '50%',
  transform: 'translateY(-50%)',
  right: '14px',
});

export const StyledClearIcon = styled(Icon)({
  background: colors.whiteOnDarkBlue60,
  '&&:hover': {
    backgroundColor: colors.whiteOnDarkBlue40,
  },
});

export const StyledSearchIcon = styled(Icon)({
  position: 'absolute',
  top: '50%',
  transform: 'translateY(-50%)',
  left: '14px',
  [`${StyledSearchInput}:disabled ~ &&`]: {
    backgroundColor: colors.whiteAlpha20,
  },
});

export interface ISearchBarProps {
  searchTerm: string;
  disabled?: boolean;
  onSearch: (searchTerm: string) => void;
  className?: string;
  disableAutoFocus?: boolean;
}

export default function SearchBar(props: ISearchBarProps) {
  const { disabled, onSearch } = props;

  const inputRef = useStyledRef<HTMLInputElement>();
  useFocusReferenceBeforePaint(inputRef, !props.disableAutoFocus);

  const onInput = useCallback(
    (event: React.FormEvent) => {
      const element = event.target as HTMLInputElement;
      onSearch(element.value);
    },
    [onSearch],
  );

  const onClear = useCallback(() => {
    onSearch('');
    inputRef.current?.blur();
  }, [inputRef, onSearch]);

  return (
    <StyledSearchContainer className={props.className}>
      <StyledSearchInput
        disabled={disabled}
        ref={inputRef}
        value={props.searchTerm}
        onInput={onInput}
        placeholder={messages.gettext('Search for...')}
      />
      <StyledSearchIcon icon="search" color="whiteAlpha60" />
      {props.searchTerm.length > 0 && (
        <StyledClearButton variant="secondary" onClick={onClear}>
          <StyledClearIcon icon="cross-circle" />
        </StyledClearButton>
      )}
    </StyledSearchContainer>
  );
}
