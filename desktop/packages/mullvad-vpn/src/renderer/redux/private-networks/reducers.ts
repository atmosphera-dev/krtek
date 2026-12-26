import {
  LocalNetworkAccessReading,
  PrivateNetworkState,
  unknownSupport,
} from '../../../shared/private-networks/types';
import { ReduxAction } from '../store';

export interface PrivateNetworksReduxState extends PrivateNetworkState {
  /** Missing until the settings have been read from the daemon. */
  policy?: LocalNetworkAccessReading;
}

const initialState: PrivateNetworksReduxState = { support: unknownSupport };

export default function (
  state: PrivateNetworksReduxState = initialState,
  action: ReduxAction,
): PrivateNetworksReduxState {
  switch (action.type) {
    case 'UPDATE_LOCAL_NETWORK_ACCESS':
      return { ...state, policy: action.policy };

    // Replaces the whole state, since a missing status means that nothing is known anymore.
    case 'UPDATE_PRIVATE_NETWORK_STATE':
      return { policy: state.policy, ...action.state };

    default:
      return state;
  }
}
