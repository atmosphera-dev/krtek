import { Url, urls } from './constants';

// One page lists every release, betas included, with the packages for all platforms.
export function getDownloadUrl(_suggestedIsBeta: boolean): Url {
  return urls.download;
}
