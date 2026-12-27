import { Icon, IconProps } from '../../../../../icon';
import { useListItemContext } from '../../../../ListItemContext';

export type ListItemItemIconProps = Omit<IconProps, 'size'>;

export function ListItemItemIcon({ ...props }: ListItemItemIconProps) {
  const { disabled } = useListItemContext();
  // The chevron of a row that opens a page is quieter than icons with a meaning of their own.
  const color = props.icon === 'chevron-right' ? 'chevron' : 'white';
  return <Icon aria-hidden="true" color={disabled ? 'whiteAlpha40' : color} {...props} />;
}
