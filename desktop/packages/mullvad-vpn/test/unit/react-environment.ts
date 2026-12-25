import { createRequire, registerHooks } from 'module';
import { pathToFileURL } from 'url';

// Import this file before anything from React, to run hooks in a unit test without a browser.

// Another package in the workspace brings its own older React, and libraries such as react-redux
// find that one first. The app has the same rule as `dedupe` in vite.config.ts, which doesn't reach
// the packages that tests load through Node.
const require = createRequire(import.meta.url);
const appReact = new Map(
  ['react', 'react/jsx-runtime', 'react/jsx-dev-runtime'].map((name) => [
    name,
    pathToFileURL(require.resolve(name)).href,
  ]),
);
registerHooks({
  resolve: (specifier, context, nextResolve) => {
    const url = appReact.get(specifier);
    return url ? { url, format: 'commonjs', shortCircuit: true } : nextResolve(specifier, context);
  },
});

// Hooks draw nothing, so React only needs something that looks like an element to attach to.
const element = { nodeType: 1, nodeName: 'DIV', tagName: 'DIV', addEventListener: () => {} };
const document = { ...element, nodeType: 9, nodeName: '#document', activeElement: null };
const window = {
  document,
  env: { platform: 'linux' },
  addEventListener: () => {},
  // React looks for the focused element inside frames.
  HTMLIFrameElement: class {},
};
Object.assign(globalThis, { window, document, IS_REACT_ACT_ENVIRONMENT: true });

export function createContainer(): Element {
  return { ...element, ownerDocument: document } as unknown as Element;
}
