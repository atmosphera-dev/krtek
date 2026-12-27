import React from 'react';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { Menu } from '../../../lib/components/menu';
import { useHistory } from '../../../lib/history';
import { IconOnlyButton } from '../../../lib/krtek';

export function AccountMenu() {
  const history = useHistory();
  const triggerRef = React.useRef<HTMLButtonElement>(null);
  const [open, setOpen] = React.useState(false);

  const toggle = React.useCallback(() => setOpen((open) => !open), []);
  const openDeleteAccount = React.useCallback(() => {
    setOpen(false);
    history.push(RoutePath.deleteAccount);
  }, [history]);

  return (
    <>
      <IconOnlyButton
        ref={triggerRef}
        icon="more-vert"
        aria-label={messages.gettext('More actions')}
        onClick={toggle}
      />
      <Menu triggerRef={triggerRef} open={open} onOpenChange={setOpen}>
        <Menu.Popup>
          <Menu.Option>
            <Menu.Option.Trigger onClick={openDeleteAccount}>
              <Menu.Option.Item>
                <Menu.Option.Item.Icon icon="trash" />
                <Menu.Option.Item.Label>
                  {messages.gettext('Delete account')}
                </Menu.Option.Item.Label>
              </Menu.Option.Item>
            </Menu.Option.Trigger>
          </Menu.Option>
        </Menu.Popup>
      </Menu>
    </>
  );
}
