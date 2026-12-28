// Returns the version of the deb and rpm packages.
//
// Replaces '-' with `~` (tilde) before the beta component, to make the version comparison
// understand that stable `YYYY.NN` is newer than beta `YYYY.NN-betaN`. Both Debian and
// Fedora do this where a tilde denotes a version component that must be sorted as earlier
// than a non-tilde version component
// https://docs.fedoraproject.org/en-US/packaging-guidelines/Versioning/#_complex_versioning
//
// Development builds also get the time of their commit in front of its hash. Hashes have no
// order, so a package manager could take a newer build for an older one. `getCommitTime` returns
// seconds since 1970 and is only called for those builds.
function linuxVersion(productVersion, getCommitTime) {
  const [version, ...prereleaseParts] = productVersion.split('-');
  const [major, minor] = version.split('.');
  const prerelease = prereleaseParts
    .join('-')
    .replace(/(^|-)dev-/, (dev) => `${dev}${formatCommitTime(getCommitTime())}-`);
  if (prerelease) {
    if (prerelease.toLowerCase().startsWith('beta')) {
      return `${major}.${minor}~${prerelease}`;
    }
    return `${major}.${minor}-${prerelease}`;
  }
  return `${major}.${minor}`;
}

// YYYYMMDDhhmmss in UTC, the same on every computer that builds the commit.
function formatCommitTime(seconds) {
  return new Date(seconds * 1000).toISOString().replace(/\D/g, '').slice(0, 14);
}

module.exports = { linuxVersion };
