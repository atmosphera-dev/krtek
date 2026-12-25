import React from 'react';
import styled from 'styled-components';

import { getReduceMotion } from '../../../lib/functions';
import { useEffectEvent } from '../../../lib/utility-hooks';
import {
  getMascotTransition,
  getRevealMaskImages,
  MASCOT_REVEAL_MS,
  mascotImages,
  MascotName,
  mascotNames,
  MascotState,
  MascotTransition,
  shouldKeepWipe,
} from '../utils';

const StyledMascot = styled.div({
  position: 'relative',
  flex: '0 1 216px',
  width: '100%',
  minHeight: 0,
  isolation: 'isolate',
});

const StyledLayer = styled.div({
  position: 'absolute',
  inset: 0,
  backgroundPosition: 'center',
  backgroundRepeat: 'no-repeat',
  // The drawings have empty space above and below the mole.
  backgroundSize: 'auto 128%',
});

const StyledOldLayer = styled(StyledLayer)({
  maskComposite: 'add',
});

const StyledNewLayer = styled(StyledLayer)({
  maskComposite: 'intersect',
  // The masks of the two layers add up to one, and so do their colors.
  mixBlendMode: 'plus-lighter',
});

interface Wipe {
  transition: MascotTransition;
  progress: number;
}

export function Mascot({ state }: { state: MascotState }) {
  const oldLayerRef = React.useRef<HTMLDivElement>(null);
  const newLayerRef = React.useRef<HTMLDivElement>(null);
  const previousRef = React.useRef<MascotState>({
    established: state.established,
    destination: state.established,
  });
  const wipeRef = React.useRef<Wipe>(undefined);

  const { established, destination } = state;

  const start = useEffectEvent((next: MascotState) => {
    const transition = getMascotTransition(previousRef.current, next);
    const active = wipeRef.current;
    previousRef.current = next;

    if (active && active.progress < 1 && shouldKeepWipe(active.transition, transition)) {
      wipeRef.current = {
        transition: { ...active.transition, mode: 'once' },
        progress: active.progress,
      };
    } else {
      const finished = transition.from === transition.to || getReduceMotion();
      wipeRef.current = { transition, progress: finished ? 1 : 0 };
    }
  });

  const draw = useEffectEvent(() => {
    if (wipeRef.current && oldLayerRef.current && newLayerRef.current) {
      drawWipe(oldLayerRef.current, newLayerRef.current, wipeRef.current);
    }
  });

  React.useLayoutEffect(() => {
    start({ established, destination });
    draw();

    let frame: number | undefined;
    let previousTime: number | undefined;
    const animate = (time: number) => {
      const wipe = wipeRef.current;
      if (wipe) {
        const elapsed = previousTime === undefined ? 0 : time - previousTime;
        previousTime = time;
        // Reduced motion can be switched on while a wipe is running.
        wipe.progress = getReduceMotion()
          ? 1
          : advanceWipe(wipe.progress, elapsed, wipe.transition.mode === 'loop');
        draw();
        frame = wipe.progress < 1 ? requestAnimationFrame(animate) : undefined;
      }
    };
    if (wipeRef.current && wipeRef.current.progress < 1) {
      frame = requestAnimationFrame(animate);
    }

    return () => {
      if (frame !== undefined) {
        cancelAnimationFrame(frame);
      }
    };
  }, [established, destination]);

  React.useEffect(preloadMascots, []);

  return (
    <StyledMascot data-testid="mascot" data-mascot={destination} aria-hidden>
      <StyledOldLayer ref={oldLayerRef} />
      <StyledNewLayer ref={newLayerRef} />
    </StyledMascot>
  );
}

function advanceWipe(progress: number, elapsed: number, loop: boolean): number {
  const next = progress + elapsed / MASCOT_REVEAL_MS;
  // While connecting the wipe starts over as long as it takes.
  return loop && next >= 1 ? 0 : Math.min(next, 1);
}

function drawWipe(oldLayer: HTMLElement, newLayer: HTMLElement, { transition, progress }: Wipe) {
  const finished = progress >= 1;
  const masks = getRevealMaskImages(progress, transition.direction, transition.band);

  oldLayer.style.backgroundImage = finished ? 'none' : getMascotUrl(transition.from);
  oldLayer.style.maskImage = finished ? 'none' : masks.from;
  newLayer.style.backgroundImage = getMascotUrl(transition.to);
  newLayer.style.maskImage = finished ? 'none' : masks.to;
}

function getMascotPath(name: MascotName): string {
  return `assets/images/mascot/${mascotImages[name].asset}.webp`;
}

function getMascotUrl(name: MascotName): string {
  return `url(${getMascotPath(name)})`;
}

// Without this the mole disappears for a moment when a state is shown for the first time.
function preloadMascots() {
  mascotNames.forEach((name) => {
    new Image().src = getMascotPath(name);
  });
}
