import { Colors } from '../../../../../foundations';
import { useSwitchContext } from '../../../SwitchContext';

export const useBorderColor = (): Colors => {
  const { checked, disabled } = useSwitchContext();
  if (checked) return 'hatYellow';
  return disabled ? 'edge' : 'controlOutline';
};
