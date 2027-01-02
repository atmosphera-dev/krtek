// The message of every row with a wrong value, the latest one last.
export type FormErrors = Readonly<Record<string, string>>;

export function addFormError(errors: FormErrors, key: string, message: string): FormErrors {
  return { ...removeFormError(errors, key), [key]: message };
}

export function removeFormError(errors: FormErrors, key: string): FormErrors {
  return Object.fromEntries(Object.entries(errors).filter(([otherKey]) => otherKey !== key));
}

// There is room for one message, so it is the one about what was typed last.
export function getShownFormError(errors: FormErrors): string | undefined {
  return Object.values(errors).at(-1);
}
