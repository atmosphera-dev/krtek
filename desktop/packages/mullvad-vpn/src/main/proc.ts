import path from 'path';

// The crates keep their upstream names, so that is what a development build finds in the cargo
// target directory. Everything that is installed is named after the app.
export function resolveBin(name: 'daemon' | 'problem-report' | 'setup') {
  return path.resolve(getBasePath(), `${getBinaryName(name)}${getExtension()}`);
}

export function getBinaryName(name: 'daemon' | 'exclude' | 'problem-report' | 'setup') {
  return process.env.NODE_ENV === 'development' ? `mullvad-${name}` : `krtek-${name}`;
}

function getBasePath(): string {
  if (process.env.NODE_ENV === 'development') {
    return (
      process.env.MULLVAD_PATH ||
      path.resolve(path.join(import.meta.dirname, '../../../../target/debug'))
    );
  } else {
    return process.resourcesPath;
  }
}

function getExtension() {
  switch (process.platform) {
    case 'win32':
      return '.exe';

    default:
      return '';
  }
}
