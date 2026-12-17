// Development-only lab for the Vie renderer (KL-014C). Reached with `#vie-lab`; production removes it.
// It only exposes the renderer and the model URL to the test scripts in design/vie-3d/review/runtime.
import { useEffect } from 'react';

import modelUrl from '../assets/vie/CH_Vie.glb?url';
import { VieCanvas } from '../vie/VieCanvas';
import { VieRenderer } from '../vie/VieRenderer';

declare global {
  interface Window {
    __vieLab?: { VieRenderer: typeof VieRenderer; modelUrl: string };
  }
}

export default function VieLab() {
  useEffect(() => {
    window.__vieLab = { VieRenderer, modelUrl };
    return () => {
      delete window.__vieLab;
    };
  }, []);

  return (
    <main className="flex min-h-screen flex-wrap items-end gap-6 bg-white p-6">
      <div id="vie-slot" className="h-[400px] w-[400px]" />
      <VieCanvas size={150} label="Vie" pose="EXP_Happy" />
    </main>
  );
}
