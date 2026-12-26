import { useSyncExternalStore } from 'react';

import { Observable } from '../utils/observable';

export function useObservable<S>(observable: Observable<S>): S {
  return useSyncExternalStore(observable.subscribe, observable.getState);
}
