import React from 'react';
import styled from 'styled-components';

import { colors } from '../foundations';
import { MaterialIconName } from './MaterialIcon';
import { RowButton, RowContent } from './Row';

// Android's switch: 52 x 32, with a thumb that grows when it is on.
const StyledTrack = styled.span<{ $checked: boolean; $disabled: boolean }>((props) => ({
  display: 'flex',
  alignItems: 'center',
  flex: 'none',
  width: '52px',
  height: '32px',
  marginLeft: '4px',
  borderRadius: '16px',
  border: '2px solid',
  borderColor: props.$checked
    ? colors.hatYellow
    : props.$disabled
      ? colors.edge
      : colors.controlOutline,
  backgroundColor: props.$checked ? colors.hatYellow : colors.black,
  opacity: props.$checked && props.$disabled ? 0.36 : 1,
  transition: 'background-color 150ms ease-out, border-color 150ms ease-out',
}));

const StyledThumb = styled.span<{ $checked: boolean; $disabled: boolean }>((props) => ({
  width: '24px',
  height: '24px',
  borderRadius: '50%',
  backgroundColor: props.$checked ? colors.black : colors.value,
  opacity: !props.$checked && props.$disabled ? 0.2 : 1,
  transform: props.$checked ? 'translateX(22px)' : 'translateX(2px) scale(0.6667)',
  transition: 'transform 150ms ease-out, background-color 150ms ease-out',
}));

interface SwitchTrackProps {
  checked: boolean;
  disabled: boolean;
}

export function SwitchTrack({ checked, disabled }: SwitchTrackProps) {
  return (
    <StyledTrack $checked={checked} $disabled={disabled} data-testid="switch-track">
      <StyledThumb $checked={checked} $disabled={disabled} />
    </StyledTrack>
  );
}

export interface SwitchRowProps {
  icon?: MaterialIconName;
  title: string;
  subtitle: string;
  subtitleColor?: string;
  checked: boolean;
  disabled?: boolean;
  onToggle: () => void;
  'data-testid'?: string;
}

// The whole row is the switch, as on Android.
export function SwitchRow({
  icon,
  title,
  subtitle,
  subtitleColor,
  checked,
  disabled = false,
  onToggle,
  'data-testid': testId,
}: SwitchRowProps) {
  const subtitleId = React.useId();

  return (
    <RowButton
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={title}
      aria-describedby={subtitleId}
      disabled={disabled}
      onClick={onToggle}
      data-testid={testId}>
      <RowContent
        icon={icon}
        title={title}
        subtitle={subtitle}
        subtitleColor={subtitleColor}
        subtitleId={subtitleId}>
        <StyledTrack $checked={checked} $disabled={disabled} data-testid="switch-track">
          <StyledThumb $checked={checked} $disabled={disabled} />
        </StyledTrack>
      </RowContent>
    </RowButton>
  );
}
