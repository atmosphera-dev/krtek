import { messages } from '../../../shared/gettext';
import { colors } from '../foundations';
import { MaterialIcon, MaterialIconName } from './MaterialIcon';
import { RowButton, RowContent } from './Row';

export interface LinkRowProps {
  icon?: MaterialIconName;
  title: string;
  onClick: () => void;
  'data-testid'?: string;
}

// A row that opens the browser.
export function LinkRow({ icon, title, ...props }: LinkRowProps) {
  return (
    <RowButton
      type="button"
      aria-description={messages.pgettext('accessibility', 'Opens externally')}
      {...props}>
      <RowContent icon={icon} title={title}>
        <MaterialIcon name="open-in-new" size={22} color={colors.chevron} />
      </RowContent>
    </RowButton>
  );
}
