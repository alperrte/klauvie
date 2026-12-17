// Runs the E03 plan off the main thread. One request in, one answer out; the main thread drops
// answers to requests it has since replaced (the cursor moved on).
import { planCurious, type CuriousRequest } from './curiousPlan';

interface Message {
  id: number;
  request: CuriousRequest;
}

self.onmessage = (event: MessageEvent<Message>) => {
  const { id, request } = event.data;
  self.postMessage({ id, result: planCurious(request) });
};
