import { useEffect, useLayoutEffect, useRef } from 'react';

import type { OnboardingStep } from '../../api/types';
import type { VieStageHandle } from '../../vie/useVieStage';
import { VieStage } from '../../vie/VieStage';

const GLIDE_MS = 400;
const GLIDE_EASING = 'cubic-bezier(0.23, 1, 0.32, 1)';

export interface OnboardingVieProps {
  vie: VieStageHandle;
  step: OnboardingStep;
}

/**
 * The one Vie of the whole setup. It stays mounted while the steps change around it; each step's
 * layout says where Vie stands, and Vie glides there from the place before.
 */
export function OnboardingVie({ vie, step }: OnboardingVieProps) {
  const { anchor, director, reduced } = vie;
  const place = useRef<DOMRect | null>(null);

  useEffect(() => {
    const onResize = () => {
      place.current = anchor.current?.getBoundingClientRect() ?? null;
    };
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [anchor]);

  useLayoutEffect(() => {
    const node = anchor.current;
    if (!node) return undefined;
    const from = place.current;
    const to = node.getBoundingClientRect();
    place.current = to;
    if (!from || reduced) return undefined;

    // The square is scaled about the middle of its floor line (onboarding.css).
    const x = from.left + from.width / 2 - (to.left + to.width / 2);
    const y = from.bottom - to.bottom;
    const glide = node.animate(
      [
        { transform: `translate(${x}px, ${y}px) scale(${from.height / to.height})` },
        { transform: 'none' },
      ],
      { duration: GLIDE_MS, easing: GLIDE_EASING },
    );
    let frame = 0;
    const follow = () => {
      director.current?.layout();
      frame = glide.playState === 'running' ? requestAnimationFrame(follow) : 0;
    };
    follow();
    return () => {
      cancelAnimationFrame(frame);
      glide.cancel();
    };
  }, [step, reduced, anchor, director]);

  return <VieStage vie={vie} />;
}
