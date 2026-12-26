// This should only contain links to the Mullvad website, for the service, and to Krtek's GitHub
// repository, for the app. No links to other websites should be added
export const urls = {
  purchase: 'https://mullvad.net/account/',
  privacyPolicy: 'https://mullvad.net/help/privacy-policy/',
  repository: 'https://github.com/atmosphera-dev/krtek',
  faq: 'https://github.com/atmosphera-dev/krtek/wiki',
  issues: 'https://github.com/atmosphera-dev/krtek/issues',
  newIssue: 'https://github.com/atmosphera-dev/krtek/issues/new',
  privacyGuide: 'https://mullvad.net/help/first-steps-towards-online-privacy/',
  download: 'https://github.com/atmosphera-dev/krtek/releases',
  lanShare: 'https://mullvad.net/help/using-mullvad-vpn-app#lan-share',
} as const;

type BaseUrl = (typeof urls)[keyof typeof urls];
type ExtendedBaseUrl = `${BaseUrl}${string}`;
export type Url = BaseUrl | ExtendedBaseUrl;
