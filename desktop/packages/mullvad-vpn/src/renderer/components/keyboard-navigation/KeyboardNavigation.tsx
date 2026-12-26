import React, { useCallback, useContext, useLayoutEffect, useMemo, useState } from 'react';
import { useLocation } from 'react-router';

import { hasBackButton } from '../../features/shell/utils';
import { usePopOrMain } from '../../history/hooks';
import { useEffectEvent } from '../../lib/utility-hooks';
import { useEffectRegisterEventListener } from './hooks';

interface IKeyboardNavigationProps {
  children: React.ReactElement | Array<React.ReactElement>;
}

// Listens for and handles keyboard shortcuts
export function KeyboardNavigation(props: IKeyboardNavigationProps) {
  const [backAction, setBackActionImpl] = useState<BackActionFn>();

  // Since the backaction is now a function we need to make sure it's not called when setting the
  // state.
  const setBackAction = useCallback((backAction: BackActionFn | undefined) => {
    setBackActionImpl(() => backAction);
  }, []);

  // Views without a back action of their own can be left as well.
  const { pathname } = useLocation();
  const popOrMain = usePopOrMain();
  const currentBackAction = backAction ?? (hasBackButton(pathname) ? popOrMain : undefined);

  useEffectRegisterEventListener(currentBackAction);

  return (
    <CurrentBackActionContext.Provider value={currentBackAction}>
      <BackActionTracker registerBackAction={setBackAction}>{props.children}</BackActionTracker>
    </CurrentBackActionContext.Provider>
  );
}

export type BackActionFn = () => void;

// What going back does right now. The back button outside of the views does the same as the keys.
export const CurrentBackActionContext = React.createContext<BackActionFn | undefined>(undefined);

interface IBackActionContext {
  parentBackAction?: BackActionFn;
  registerBackAction: (backAction: BackActionFn) => void;
  removeBackAction: (backAction: BackActionFn) => void;
}

export const BackActionContext = React.createContext<IBackActionContext>({
  registerBackAction(_backAction) {
    throw new Error('Missing BackActionContext');
  },
  removeBackAction(_backAction) {
    throw new Error('Missing BackActionContext');
  },
});

interface IBackActionProps {
  disabled?: boolean;
  action: BackActionFn;
  children: React.ReactNode;
}

// Component for registering back actions, e.g. navigate back or close modal.
export function BackAction(props: IBackActionProps) {
  const { registerBackAction, removeBackAction } = useContext(BackActionContext);
  const [childrenBackAction, setChildrenBackActionImpl] = useState<BackActionFn>();

  // Since the backaction is now a function we need to make sure it's not called when setting the
  // state.
  const setChildrenBackAction = useCallback((backAction: BackActionFn | undefined) => {
    setChildrenBackActionImpl(() => backAction);
  }, []);

  // Each back action needs to be unique to make `removeBackAction` work. This is accomplished by
  // wrapping it in a callback. This was an issue since `history.pop`, which is commonly used as a
  // back action, is the same function for every component.
  const backAction = useCallback(() => {
    (childrenBackAction ?? props.action)();
  }, [props.action, childrenBackAction]);

  // Every time the action or the disabled property changes the action needs to be reregistered.
  // All of it happens before anything is drawn, so that a key never does what it did before.
  useLayoutEffect((): (() => void) | void => {
    if (!props.disabled && backAction) {
      registerBackAction(backAction);
      return () => removeBackAction(backAction);
    }
  }, [props.disabled, backAction, registerBackAction, removeBackAction]);

  // Every back action keeps track of the back actions in its subtree. This makes it possible to
  // always use the action furthest down in the tree.
  return (
    <BackActionTracker registerBackAction={setChildrenBackAction} parentBackAction={props.action}>
      {props.children}
    </BackActionTracker>
  );
}

interface IBackActionTracker {
  parentBackAction?: BackActionFn;
  registerBackAction: (backAction: BackActionFn | undefined) => void;
  children: React.ReactNode;
}

// This component keeps track of all registered back actions in it's subtree and reports one of them
// to it's parent.
function BackActionTracker(props: IBackActionTracker) {
  const [backActions, setBackActions] = useState<Array<BackActionFn>>([]);

  const registerBackAction = useCallback((backAction: BackActionFn) => {
    setBackActions((backActions) => [...backActions, backAction]);
  }, []);
  const removeBackAction = useCallback((backAction: BackActionFn) => {
    setBackActions((backActions) => backActions.filter((action) => action !== backAction));
  }, []);
  const backActionContext = useMemo(
    () => ({ parentBackAction: props.parentBackAction, registerBackAction, removeBackAction }),
    [props.parentBackAction, registerBackAction, removeBackAction],
  );

  const registerBackActionEvent = useEffectEvent((backActions: Array<BackActionFn>) => {
    props.registerBackAction(backActions.at(0));
  });

  useLayoutEffect(() => registerBackActionEvent(backActions), [backActions]);

  return (
    <BackActionContext.Provider value={backActionContext}>
      {props.children}
    </BackActionContext.Provider>
  );
}
