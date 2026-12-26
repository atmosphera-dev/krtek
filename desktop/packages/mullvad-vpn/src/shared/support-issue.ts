import { urls } from './constants';

// GitHub gives up on longer links. This only decides how the text gets there, it is never
// shortened.
const MAX_URL_LENGTH = 4096;

// Complete outgoing text. The review, the browser and the clipboard all use this same value.
export interface SupportIssue {
  title: string;
  body: string;
  // Link which fills in title and body, or undefined if the user has to paste the text.
  prefilledUrl?: `${typeof urls.newIssue}${string}`;
}

export interface SupportIssueDetails {
  appVersion: string;
  platform: string;
}

// Same as SupportIssueUseCase.kt in the Android app
export function createSupportIssue(
  title: string,
  message: string,
  details: SupportIssueDetails,
): SupportIssue {
  const separator = message === '' ? '' : '\n\n';
  const body = `${message}${separator}App version: ${details.appVersion}\nPlatform: ${details.platform}`;

  return { title, body, prefilledUrl: createPrefilledUrl(title, body) };
}

function createPrefilledUrl(title: string, body: string): SupportIssue['prefilledUrl'] {
  try {
    const query = `title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`;
    const url = `${urls.newIssue}?${query}` as const;
    return url.length <= MAX_URL_LENGTH ? url : undefined;
  } catch {
    // Lone surrogates can't be encoded. Copying keeps them.
    return undefined;
  }
}
