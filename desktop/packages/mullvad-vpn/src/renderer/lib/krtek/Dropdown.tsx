import React from 'react';
import styled from 'styled-components';

import { colors, krtekRadius, krtekType } from '../foundations';
import { dropdownKeyAction, highlightedOption } from './dropdown-keys';
import { dropdownPlacement, visibleArea } from './dropdown-placement';
import { MaterialIcon } from './MaterialIcon';

const MENU_GAP = 8;

const StyledDropdown = styled.div({
  position: 'relative',
});

const StyledTrigger = styled.button<{ $open: boolean }>(krtekType.body, (props) => ({
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  gap: '12px',
  width: '100%',
  height: '56px',
  padding: '0 17px',
  borderRadius: krtekRadius.group,
  backgroundColor: colors.panel,
  color: colors.ink,
  textAlign: 'left',
  // The thicker edge of an open dropdown is drawn inside, so its text stays where it is.
  boxShadow: `inset 0 0 0 ${props.$open ? `2px ${colors.hatYellow}` : `1px ${colors.edge}`}`,
  '&:disabled': {
    opacity: 0.36,
  },
  '&:not(:disabled):hover': {
    backgroundColor: colors.menuPanel,
  },
  '&:focus-visible': {
    outline: props.$open ? 'none' : `2px solid ${colors.ink}`,
    outlineOffset: '2px',
  },
}));

const StyledSelected = styled.span<{ $placeholder: boolean }>((props) => ({
  minWidth: 0,
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
  color: props.$placeholder ? colors.value : colors.ink,
}));

// Covers what is below instead of pushing it down.
const StyledMenu = styled.ul({
  position: 'absolute',
  zIndex: 2,
  top: '100%',
  left: 0,
  right: 0,
  margin: `${MENU_GAP}px 0`,
  '&[data-placement="above"]': {
    top: 'auto',
    bottom: '100%',
    boxShadow: `0 -8px 16px ${colors.black}`,
  },
  padding: '4px 0',
  overflow: 'hidden',
  border: `1px solid ${colors.menuEdge}`,
  borderRadius: krtekRadius.group,
  backgroundColor: colors.menuPanel,
  boxShadow: `0 8px 20px ${colors.black}`,
  scrollMargin: `${MENU_GAP}px 0`,
});

const StyledOption = styled.li<{ $highlighted: boolean }>((props) => ({
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  padding: '9px 16px',
  backgroundColor: props.$highlighted ? colors.menuEdge : 'transparent',
}));

const StyledOptionTexts = styled.span({
  display: 'flex',
  flexDirection: 'column',
  flex: 1,
  minWidth: 0,
  overflowWrap: 'anywhere',
});

const StyledOptionTitle = styled.span(krtekType.title, {
  color: colors.ink,
});

const StyledOptionHelp = styled.span(krtekType.text, {
  color: colors.value,
});

const StyledCheckSlot = styled.span({
  flex: 'none',
  width: '24px',
  height: '24px',
});

export interface DropdownOption<T extends string> {
  value: T;
  text: string;
  help?: string;
}

export interface DropdownProps<T extends string> {
  /** For screen readers. */
  label: string;
  options: Array<DropdownOption<T>>;
  /** Missing when the user has to choose. */
  value?: T;
  placeholder: string;
  disabled?: boolean;
  onSelect: (value: T) => void;
  'data-testid'?: string;
}

export function Dropdown<T extends string>({
  label,
  options,
  value,
  placeholder,
  disabled = false,
  onSelect,
  'data-testid': testId,
}: DropdownProps<T>) {
  const menuId = React.useId();
  const [open, setOpen] = React.useState(false);
  const [lastHighlighted, setHighlighted] = React.useState(0);
  const highlighted = highlightedOption(lastHighlighted, options.length);
  const triggerRef = React.useRef<HTMLButtonElement>(null);
  const menuRef = React.useRef<HTMLUListElement>(null);
  const selected = options.findIndex((option) => option.value === value);
  const optionId = (index: number) => `${menuId}-${index}`;

  // The height of the menu is only known once it is there.
  React.useLayoutEffect(() => {
    const menu = menuRef.current;
    const trigger = triggerRef.current;
    if (open && menu && trigger) {
      const area = visibleArea(trigger);
      const { top, bottom } = trigger.getBoundingClientRect();
      menu.dataset.placement = dropdownPlacement(
        menu.offsetHeight + 2 * MENU_GAP,
        area.bottom - bottom,
        top - area.top,
      );
      // Only scrolls when it fits on neither side.
      menu.scrollIntoView({ block: 'nearest' });
      // And in a menu that is taller than the page, to what is chosen now.
      menu.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
    }
  }, [open]);

  const close = React.useCallback(() => setOpen(false), []);
  const show = React.useCallback(() => {
    setHighlighted(Math.max(selected, 0));
    setOpen(true);
  }, [selected]);
  const select = React.useCallback(
    (index: number) => {
      close();
      if (options[index]) {
        onSelect(options[index].value);
      }
    },
    [options, onSelect, close],
  );

  const onKeyDown = React.useCallback(
    (event: React.KeyboardEvent) => {
      const action = dropdownKeyAction(event.key, open, highlighted, options.length);
      if (action === undefined) {
        return;
      }
      // Escape closes the menu and is then not about the page.
      event.preventDefault();
      switch (action.type) {
        case 'open':
          return show();
        case 'close':
          return close();
        case 'highlight':
          setHighlighted(action.index);
          // Only for the keyboard. What the mouse points at can be seen already.
          document
            .getElementById(`${menuId}-${action.index}`)
            ?.scrollIntoView({ block: 'nearest' });
          return;
        case 'select':
          return select(action.index);
      }
    },
    [open, highlighted, options.length, menuId, show, close, select],
  );

  return (
    <StyledDropdown data-testid={testId}>
      <StyledTrigger
        ref={triggerRef}
        type="button"
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-activedescendant={open && options.length > 0 ? optionId(highlighted) : undefined}
        disabled={disabled}
        $open={open}
        onClick={open ? close : show}
        onKeyDown={onKeyDown}
        onBlur={close}>
        <StyledSelected $placeholder={selected < 0}>
          {options[selected]?.text ?? placeholder}
        </StyledSelected>
        <MaterialIcon
          name={open ? 'keyboard-arrow-up' : 'keyboard-arrow-down'}
          color={open ? colors.hatYellow : colors.chevron}
        />
      </StyledTrigger>
      {open && (
        <StyledMenu ref={menuRef} id={menuId} role="listbox" aria-label={label}>
          {options.map((option, index) => (
            <Option
              key={option.value}
              id={optionId(index)}
              option={option}
              index={index}
              selected={index === selected}
              highlighted={index === highlighted}
              onHighlight={setHighlighted}
              onSelect={select}
            />
          ))}
        </StyledMenu>
      )}
    </StyledDropdown>
  );
}

interface OptionProps {
  id: string;
  option: DropdownOption<string>;
  index: number;
  selected: boolean;
  highlighted: boolean;
  onHighlight: (index: number) => void;
  onSelect: (index: number) => void;
}

function Option({ id, option, index, selected, highlighted, onHighlight, onSelect }: OptionProps) {
  const onClick = React.useCallback(() => onSelect(index), [onSelect, index]);
  const onMouseMove = React.useCallback(() => onHighlight(index), [onHighlight, index]);

  return (
    <StyledOption
      id={id}
      role="option"
      aria-selected={selected}
      $highlighted={highlighted}
      onMouseDown={keepFocus}
      onMouseMove={onMouseMove}
      onClick={onClick}>
      <StyledOptionTexts>
        <StyledOptionTitle>{option.text}</StyledOptionTitle>
        {option.help && <StyledOptionHelp>{option.help}</StyledOptionHelp>}
      </StyledOptionTexts>
      <StyledCheckSlot>
        {selected && <MaterialIcon name="check" color={colors.hatYellow} />}
      </StyledCheckSlot>
    </StyledOption>
  );
}

// The menu closes when the dropdown loses the focus, which would come before the click.
function keepFocus(event: React.MouseEvent) {
  event.preventDefault();
}
