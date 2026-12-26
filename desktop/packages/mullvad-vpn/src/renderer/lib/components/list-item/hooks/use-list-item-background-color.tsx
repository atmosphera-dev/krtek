import { levels } from '../levels';
import { useListItemContext } from '../ListItemContext';

export const useListItemBackgroundColor = () => {
  const { level } = useListItemContext();
  return levels[level].background;
};
