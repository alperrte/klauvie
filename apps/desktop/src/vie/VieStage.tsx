import fallbackSrc from '../assets/vie/vie-fallback.webp';
import type { VieStageHandle } from './useVieStage';

/**
 * Vie on a screen: the 3D stage, and the square Vie stands in with the still image until the model
 * is ready. Purely decorative for assistive technology: every fact is written elsewhere. The
 * screen's layout sizes and places `.desk-vie`; the stage fills the nearest positioned ancestor.
 */
export function VieStage({ vie }: { vie: VieStageHandle }) {
  const { phase, use3d, stage, anchor, handlers } = vie;
  return (
    <>
      {use3d ? <div ref={stage} className="desk-stage" aria-hidden="true" /> : null}
      <div
        {...handlers}
        ref={anchor}
        className="desk-vie"
        aria-hidden="true"
        data-vie-phase={phase}
      >
        {phase !== 'ready' ? <img src={fallbackSrc} alt="" draggable={false} /> : null}
      </div>
    </>
  );
}
