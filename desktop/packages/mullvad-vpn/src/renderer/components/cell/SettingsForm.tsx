import React, { useCallback, useContext, useEffect, useId, useMemo, useState } from 'react';

import { useEffectEvent } from '../../lib/utility-hooks';
import { addFormError, FormErrors, getShownFormError, removeFormError } from './form-errors';

interface SettingsFormContext {
  formSubmittable: boolean;
  reportInputSubmittable: (key: string, submittable: boolean) => void;
  removeInput: (key: string) => void;
  shownError?: string;
  setError: (key: string, errorMessage: string) => void;
  unsetError: (key: string) => void;
}

// Keep track of all submittable and non submittable inputs in a form to enable e.g. buttons to
// become enabled/disabled based on input states.
const settingsFormContext = React.createContext<SettingsFormContext | undefined>(undefined);

function useSettingsFormContext() {
  return useContext(settingsFormContext);
}

// Hook that returns whether or not the form is submittable for use in form container.
export function useSettingsFormSubmittable() {
  const context = useSettingsFormContext();
  return context?.formSubmittable ?? true;
}

// What is wrong with the form, for the container to show.
export function useSettingsFormError() {
  return useSettingsFormContext()?.shownError;
}

// Lets a row report its error to the form, which shows it.
export function useSettingsFormErrorReporter() {
  const context = useSettingsFormContext();
  const setError = context?.setError;
  const unsetError = context?.unsetError;
  const key = useId();

  const reportError = useCallback(
    (errorMessage: string) => setError?.(key, errorMessage),
    [setError, key],
  );
  const unsetErrorImpl = useCallback(() => unsetError?.(key), [unsetError, key]);

  useEffect(() => () => unsetErrorImpl(), [unsetErrorImpl]);

  return { reportError, unsetError: unsetErrorImpl };
}

// Hook that returns function that input can use to report if it's submittable or not.
export function useSettingsFormSubmittableReporter() {
  const context = useSettingsFormContext();

  // Each form needs an unique ID, this key is part of that ID.
  const key = useId();

  const reportInputSubmittable = useCallback(
    (submittable: boolean) => {
      context?.reportInputSubmittable(key, submittable);
    },
    [context, key],
  );

  const clearRequiredFields = useEffectEvent(() => {
    context?.removeInput(key);
  });

  useEffect(() => {
    // Remove from required fields if unmounted.
    return () => clearRequiredFields();
  }, []);

  return reportInputSubmittable;
}

export function SettingsForm(props: React.PropsWithChildren) {
  const [inputStatuses, setInputStatuses] = useState<Record<string, boolean>>({});

  const reportInputSubmittable = useCallback((key: string, submittable: boolean) => {
    setInputStatuses((prevInputStatuses) => ({ ...prevInputStatuses, [key]: submittable }));
  }, []);

  const removeInput = useCallback((key: string) => {
    setInputStatuses((prevInputStatuses) => {
      const inputStatuses = { ...prevInputStatuses };
      delete inputStatuses[key];
      return inputStatuses;
    });
  }, []);

  const [errors, setErrors] = useState<FormErrors>({});

  const setError = useCallback((key: string, errorMessage: string) => {
    setErrors((prevErrors) => addFormError(prevErrors, key, errorMessage));
  }, []);

  const unsetError = useCallback((key: string) => {
    setErrors((prevErrors) => removeFormError(prevErrors, key));
  }, []);

  const value = useMemo(
    () => ({
      formSubmittable: Object.values(inputStatuses).every((item) => item === true),
      reportInputSubmittable,
      removeInput,
      shownError: getShownFormError(errors),
      setError,
      unsetError,
    }),
    [inputStatuses, removeInput, reportInputSubmittable, errors, setError, unsetError],
  );

  return (
    <settingsFormContext.Provider value={value}>{props.children}</settingsFormContext.Provider>
  );
}
