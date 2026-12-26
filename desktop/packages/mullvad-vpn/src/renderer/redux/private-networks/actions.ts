import {
  LocalNetworkAccessReading,
  PrivateNetworkState,
} from '../../../shared/private-networks/types';

export interface UpdateLocalNetworkAccessAction {
  type: 'UPDATE_LOCAL_NETWORK_ACCESS';
  policy?: LocalNetworkAccessReading;
}

export interface UpdatePrivateNetworkStateAction {
  type: 'UPDATE_PRIVATE_NETWORK_STATE';
  state: PrivateNetworkState;
}

export type PrivateNetworksAction =
  | UpdateLocalNetworkAccessAction
  | UpdatePrivateNetworkStateAction;

function updateLocalNetworkAccess(
  policy?: LocalNetworkAccessReading,
): UpdateLocalNetworkAccessAction {
  return { type: 'UPDATE_LOCAL_NETWORK_ACCESS', policy };
}

function updatePrivateNetworkState(state: PrivateNetworkState): UpdatePrivateNetworkStateAction {
  return { type: 'UPDATE_PRIVATE_NETWORK_STATE', state };
}

export default { updateLocalNetworkAccess, updatePrivateNetworkState };
