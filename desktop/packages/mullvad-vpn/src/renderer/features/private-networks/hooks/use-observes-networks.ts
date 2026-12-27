import { useSelector } from '../../../redux/store';

/** False when this daemon can't tell which network the computer is on. */
export function useObservesNetworks(): boolean {
  return useSelector(
    (state) => state.privateNetworks.localNetworkStatus?.observerAvailable !== false,
  );
}
