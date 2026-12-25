import { describe, expect, it } from 'vitest';

import { urls } from '../../src/shared/constants';
import { createSupportIssue } from '../../src/shared/support-issue';

const details = { appVersion: '2026.12-dev-abcdef', platform: 'linux' };
const detailsText = 'App version: 2026.12-dev-abcdef\nPlatform: linux';

function createIssue(message: string, title = 'Report a problem') {
  return createSupportIssue(title, message, details);
}

// The cases are the ones of SupportIssueUseCaseTest.kt
describe('Support issue', () => {
  it('should open the Krtek repository', () => {
    expect(createIssue('Help').prefilledUrl).toMatch(
      /^https:\/\/github\.com\/atmosphera-dev\/krtek\/issues\/new\?title=/,
    );
  });

  it('should encode title and message without adding query parameters', () => {
    const issue = createIssue('Wi-Fi & DNS? 中文\nline + two', 'API & unreachable?');
    const query = new URL(issue.prefilledUrl!).searchParams;

    expect([...query.keys()]).toEqual(['title', 'body']);
    expect(query.get('title')).toBe('API & unreachable?');
    expect(query.get('body')).toBe(`Wi-Fi & DNS? 中文\nline + two\n\n${detailsText}`);
    expect(query.get('body')).toBe(issue.body);
  });

  it('should only contain basic details if the message is empty', () => {
    expect(createIssue('').body).toBe(detailsText);
  });

  it('should not hide or change anything the user wrote', () => {
    const message = 'Account 1234567890123456 or 1234 5678 9012 3456';
    expect(createIssue(message).body).toBe(`${message}\n\n${detailsText}`);
  });

  it('should not offer a link for a text which is too long, nor shorten the text', () => {
    const message = '🦔 & 中文\n'.repeat(2000);
    const issue = createIssue(message);

    expect(issue.prefilledUrl).toBeUndefined();
    expect(issue.body).toBe(`${message}\n\n${detailsText}`);
  });

  it('should use links of up to 4096 characters', () => {
    const shortest = createIssue('a').prefilledUrl!.length;
    const longest = 'a'.repeat(4096 - shortest + 1);

    expect(createIssue(longest).prefilledUrl).toHaveLength(4096);
    expect(createIssue(`${longest}a`).prefilledUrl).toBeUndefined();
  });

  it('should not offer a link for text which can not be encoded', () => {
    for (const text of ['isolated \uD800', 'isolated \uDC00']) {
      expect(createIssue(text).prefilledUrl).toBeUndefined();
      expect(createIssue(text).body).toBe(`${text}\n\n${detailsText}`);
      expect(createIssue('message', text).prefilledUrl).toBeUndefined();
    }
  });

  it('should never go to Mullvad', () => {
    for (const url of [urls.newIssue, urls.issues, urls.faq, urls.download]) {
      expect(url).toMatch(/^https:\/\/github\.com\/atmosphera-dev\/krtek\//);
    }
  });
});
