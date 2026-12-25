import React from 'react';

const SHOWN_FOR = 10_000;

/** A text that goes away again by itself, like the messages that Android shows for a moment. */
export function useTemporaryText(text: string | undefined): string | undefined {
  const [expired, setExpired] = React.useState(false);

  // Ready for the next text, also when it is the same one.
  if (text === undefined && expired) {
    setExpired(false);
  }

  React.useEffect(() => {
    if (text === undefined) {
      return undefined;
    }
    const timeout = setTimeout(() => setExpired(true), SHOWN_FOR);
    return () => clearTimeout(timeout);
  }, [text]);

  return expired ? undefined : text;
}
