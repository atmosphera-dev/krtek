import styled from 'styled-components';

import { measurements } from '../../../../common-styles';
import SearchBar, { type ISearchBarProps } from '../../../../SearchBar';

export type SearchBarProps = ISearchBarProps;

export const StyledSearchBar = styled(SearchBar)({
  marginBottom: measurements.buttonVerticalMargin,
});

export function ApplicationSearchBar(props: SearchBarProps) {
  return <StyledSearchBar {...props} />;
}
