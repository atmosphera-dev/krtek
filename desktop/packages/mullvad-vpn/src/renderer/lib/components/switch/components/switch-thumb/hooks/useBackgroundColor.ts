import { Colors } from '../../../../../foundations';
import { useSwitchContext } from '../../../SwitchContext';

export const useBackgroundColor = (): Colors => {
  const { checked } = useSwitchContext();
  return checked ? 'black' : 'value';
};
