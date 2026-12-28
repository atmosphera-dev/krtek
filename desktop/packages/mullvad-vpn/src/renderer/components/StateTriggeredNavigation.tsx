import { useEffect, useRef } from 'react';
import { useLocation } from 'react-router';

import { RoutePath } from '../../shared/routes';
import { useScheduler } from '../../shared/scheduler';
import { getNextAccountRoute, getRedirect, isAccountRoute } from '../features/mullvad-access';
import { getBaseToOpen, getNavigationBase } from '../lib/functions/navigation-base';
import { TransitionType, useHistory } from '../lib/history';
import { useEffectEvent } from '../lib/utility-hooks';
import { LoginState } from '../redux/account/reducers';
import { useSelector } from '../redux/store';

export default function StateTriggeredNavigation() {
  const history = useHistory();

  const connectedToDaemon = useSelector((state) => state.userInterface.connectedToDaemon);
  const keepingPage = useSelector((state) => state.userInterface.keptPages > 0);
  const loginState = useSelector((state) => state.account.status);

  const delayScheduler = useScheduler();

  const nextBase = getNavigationBase(connectedToDaemon);
  const prevBase = useRef<RoutePath>(nextBase);

  const { pathname } = useLocation();
  const prevLoginState = useRef<LoginState>(loginState);

  // The user may have opened something else in the meantime, or the account may be gone again.
  const completeLogin = useEffectEvent(
    (loginPath: RoutePath, nextPath: RoutePath, transition?: TransitionType) => {
      if (
        history.location.pathname === loginPath &&
        getNextAccountRoute(loginPath, loginState) === nextPath
      ) {
        history.reset(nextPath, { transition });
      }
    },
  );

  const navigate = useEffectEvent((nextPath: RoutePath) => {
    const currentPath = history.location.pathname as RoutePath;

    if (currentPath !== nextPath) {
      delayScheduler.cancel();

      const transition = getNavigationTransition(currentPath, nextPath);
      const delay = getNavigationDelay(currentPath, nextPath);

      if (delay) {
        delayScheduler.schedule(() => {
          completeLogin(currentPath, nextPath, transition);
        }, delay);
      } else {
        history.reset(nextPath, { transition });
      }
    }
  });

  const updateAccountRoute = useEffectEvent((loginState: LoginState) => {
    const nextPath = getNextAccountRoute(
      history.location.pathname,
      loginState,
      prevLoginState.current,
    );
    prevLoginState.current = loginState;
    if (loginState.type !== 'ok') {
      // The next account must not get to see anything of this one.
      history.forget(isAccountRoute);
    }
    if (nextPath) {
      navigate(nextPath);
    }
  });

  const leaveUnavailableRoute = useEffectEvent((pathname: string) => {
    const nextPath = getRedirect(pathname, loginState);
    if (nextPath) {
      navigate(nextPath);
    }
  });

  useEffect(() => {
    const baseToOpen = getBaseToOpen(prevBase.current, nextBase, keepingPage);
    if (baseToOpen) {
      prevBase.current = baseToOpen;
      navigate(baseToOpen);
    }
  }, [nextBase, keepingPage]);

  useEffect(() => updateAccountRoute(loginState), [loginState]);
  useEffect(() => leaveUnavailableRoute(pathname), [pathname]);

  return null;
}

// Leaves the result of logging in on the screen for a moment.
function getNavigationDelay(currentPath: RoutePath, nextPath: RoutePath): number | void {
  if (
    currentPath === RoutePath.login &&
    (nextPath === RoutePath.main || nextPath === RoutePath.expired)
  ) {
    return 1000;
  }
}

function getNavigationTransition(currentPath: RoutePath, nextPath: RoutePath) {
  // First level contains the possible next locations and the second level contains the
  // possible current locations.
  const navigationTransitions: Partial<
    Record<RoutePath, Partial<Record<RoutePath | '*', TransitionType>>>
  > = {
    [RoutePath.launch]: {
      [RoutePath.login]: TransitionType.pop,
      [RoutePath.main]: TransitionType.pop,
      '*': TransitionType.dismiss,
    },
    [RoutePath.login]: {
      [RoutePath.launch]: TransitionType.push,
      [RoutePath.main]: TransitionType.pop,
      [RoutePath.tooManyDevices]: TransitionType.pop,
      '*': TransitionType.dismiss,
    },
    [RoutePath.main]: {
      [RoutePath.launch]: TransitionType.push,
      '*': TransitionType.pop,
    },
    [RoutePath.expired]: {
      [RoutePath.launch]: TransitionType.push,
      [RoutePath.login]: TransitionType.push,
      [RoutePath.tooManyDevices]: TransitionType.push,
      '*': TransitionType.dismiss,
    },
    [RoutePath.timeAdded]: {
      [RoutePath.expired]: TransitionType.push,
      [RoutePath.redeemVoucher]: TransitionType.push,
      '*': TransitionType.dismiss,
    },
    [RoutePath.tooManyDevices]: {
      [RoutePath.login]: TransitionType.push,
    },
  };

  return navigationTransitions[nextPath]?.[currentPath] ?? navigationTransitions[nextPath]?.['*'];
}
