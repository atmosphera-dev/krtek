import React from 'react';

import {
  createRow,
  removeRow,
  replaceRow,
  Row,
} from '../../features/private-networks/utils/rows';
import { OutlinedField } from './Field';
import { textAfterPaste } from './text-after-paste';
import { TextAction } from './TextAction';

export interface RepeatedFieldsProps {
  rows: Row[];
  onChange: (rows: Row[]) => void;
  label: string;
  placeholder: string;
  addText: string;
  /** For screen readers. Counts from 1. */
  removeText: (position: number) => string;
  problemText?: (row: Row) => string | undefined;
  hint?: (row: Row) => string | undefined;
  /** Several values that are typed or pasted into one field get a field each. */
  split?: (text: string) => string[];
  disabled?: boolean;
  'data-testid'?: string;
}

const keepWhole = (text: string) => [text];

// A list of ranges or domains, one field for each. There is always a field to type in.
export function RepeatedFields({
  rows,
  onChange,
  label,
  placeholder,
  addText,
  removeText,
  problemText,
  hint,
  split = keepWhole,
  disabled = false,
  'data-testid': testId,
}: RepeatedFieldsProps) {
  const [emptyRow] = React.useState(() => createRow());
  const shown = React.useMemo(() => (rows.length > 0 ? rows : [emptyRow]), [rows, emptyRow]);
  const fields = React.useRef(new Map<string, HTMLInputElement>());
  const nextFocus = React.useRef<string>(undefined);

  // The field to go to exists only after the parent has taken over the new rows.
  React.useEffect(() => {
    const field = nextFocus.current && fields.current.get(nextFocus.current);
    if (field) {
      nextFocus.current = undefined;
      field.focus();
    }
  });

  const register = React.useCallback((id: string, field: HTMLInputElement | null) => {
    if (field) {
      fields.current.set(id, field);
    } else {
      fields.current.delete(id);
    }
  }, []);

  const changeText = React.useCallback(
    (id: string, text: string) => {
      const texts = split(text);
      const changed = replaceRow(shown, id, texts);
      if (texts.length > 1) {
        const position = changed.findIndex((row) => row.id === id);
        nextFocus.current = changed[position + texts.length - 1].id;
      }
      onChange(changed);
    },
    [shown, split, onChange],
  );

  const remove = React.useCallback(
    (id: string) => {
      const position = shown.findIndex((row) => row.id === id);
      const remaining = removeRow(shown, id);
      // Keyboard users go on with the field that takes its place.
      nextFocus.current = (remaining[position] ?? remaining[position - 1] ?? emptyRow).id;
      onChange(remaining);
    },
    [shown, emptyRow, onChange],
  );

  const add = React.useCallback(() => {
    const row = createRow();
    nextFocus.current = row.id;
    onChange([...rows, row]);
  }, [rows, onChange]);

  // Always there, so that the button doesn't come and go while typing.
  const canAdd = shown.every((row) => row.text !== '' && problemText?.(row) === undefined);

  return (
    <>
      {shown.map((row, index) => (
        <RepeatedField
          key={row.id}
          row={row}
          label={label}
          placeholder={placeholder}
          removeLabel={removeText(index + 1)}
          canRemove={!disabled && (row.text !== '' || shown.length > 1)}
          problemText={problemText?.(row)}
          hint={hint?.(row)}
          disabled={disabled}
          register={register}
          onChangeText={changeText}
          onRemove={remove}
          data-testid={testId}
        />
      ))}
      <TextAction icon="add" disabled={disabled || !canAdd} onClick={add}>
        {addText}
      </TextAction>
    </>
  );
}

interface RepeatedFieldProps {
  row: Row;
  label: string;
  placeholder: string;
  removeLabel: string;
  canRemove: boolean;
  problemText?: string;
  hint?: string;
  disabled: boolean;
  register: (id: string, field: HTMLInputElement | null) => void;
  onChangeText: (id: string, text: string) => void;
  onRemove: (id: string) => void;
  'data-testid'?: string;
}

function RepeatedField({
  row: { id, text },
  removeLabel,
  canRemove,
  register,
  onChangeText,
  onRemove,
  ...props
}: RepeatedFieldProps) {
  const ref = React.useCallback(
    (field: HTMLInputElement | null) => register(id, field),
    [register, id],
  );
  const onValueChange = React.useCallback(
    (value: string) => onChangeText(id, value),
    [onChangeText, id],
  );
  const onClick = React.useCallback(() => onRemove(id), [onRemove, id]);

  // A field drops line breaks, which would join a pasted list into one value.
  const onPaste = React.useCallback(
    (event: React.ClipboardEvent<HTMLInputElement>) => {
      const pasted = event.clipboardData.getData('text');
      if (/[\r\n]/.test(pasted.trim())) {
        event.preventDefault();
        const { selectionStart, selectionEnd } = event.currentTarget;
        onChangeText(id, textAfterPaste(text, pasted, selectionStart, selectionEnd));
      }
    },
    [onChangeText, id, text],
  );

  return (
    <OutlinedField
      ref={ref}
      value={text}
      onValueChange={onValueChange}
      onPaste={onPaste}
      remove={{ label: removeLabel, disabled: !canRemove, onClick }}
      {...props}
    />
  );
}
