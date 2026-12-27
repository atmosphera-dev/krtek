import { useSelector } from '../../../redux/store';

/** True while traffic to WireGuard and local ranges can go out directly, although it should not. */
export function useRangesUnprotected(): boolean {
  return useSelector(
    (state) => state.privateNetworks.localNetworkStatus?.unprotected !== undefined,
  );
}
