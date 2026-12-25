import styled from 'styled-components';

// File names in `assets/icons/material`, named after the Material icons that Android uses.
export type MaterialIconName =
  | 'account-circle'
  | 'account-tree'
  | 'add'
  | 'alt-route'
  | 'arrow-back'
  | 'auto-awesome'
  | 'block'
  | 'check'
  | 'close'
  | 'info'
  | 'keyboard-arrow-down'
  | 'keyboard-arrow-right'
  | 'keyboard-arrow-up'
  | 'place'
  | 'refresh'
  | 'security'
  | 'settings'
  | 'storage'
  | 'vpn-key';

interface MaterialIconProps {
  name: MaterialIconName;
  size?: number;
  color?: string;
  className?: string;
}

const StyledIcon = styled.span<{ $name: string; $size: number; $color: string }>((props) => ({
  display: 'block',
  flex: 'none',
  width: `${props.$size}px`,
  height: `${props.$size}px`,
  maskImage: `url(assets/icons/material/${props.$name}.svg)`,
  maskSize: 'contain',
  maskRepeat: 'no-repeat',
  backgroundColor: props.$color,
}));

// Icons only decorate a text or a labelled button, so they are hidden from screen readers.
export function MaterialIcon({
  name,
  size = 24,
  color = 'currentColor',
  className,
}: MaterialIconProps) {
  return <StyledIcon $name={name} $size={size} $color={color} className={className} aria-hidden />;
}
