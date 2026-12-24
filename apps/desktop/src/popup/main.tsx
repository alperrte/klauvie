import '../styles/fonts';
import '../styles/index.css';
import '../styles/popup.css';

import { StrictMode, useCallback, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';

import { api, onPopupClosing, onPopupUpdate } from '../api/client';
import { LANGUAGE_STORAGE_KEY, loadLanguagePreference } from '../i18n';
import { PopupVie } from '../vie/PopupVie';
import { Popup } from './Popup';
import { usePopup } from './usePopup';
import { usePopupHold } from './usePopupHold';

/** The popup window's page. Its only data is `usePopup`; it asks the backend for nothing else. */
function PopupApp() {
  const view = usePopup();

  // The main window owns the language setting; the popup shares its storage and follows it.
  useEffect(() => {
    const follow = (event: StorageEvent) => {
      if (event.key === LANGUAGE_STORAGE_KEY || event.key === null) loadLanguagePreference();
    };
    window.addEventListener('storage', follow);
    return () => window.removeEventListener('storage', follow);
  }, []);

  const id = view?.id;

  // The backend announces a close a moment before it happens, so Vie can leave. Any new state
  // (another notification, or this one shown again) cancels the leaving.
  const [closing, setClosing] = useState(false);
  useEffect(() => {
    const unlisten = [
      onPopupClosing(() => setClosing(true)),
      onPopupUpdate(() => setClosing(false)),
    ];
    return () => {
      for (const pending of unlisten) {
        pending.then((stop) => stop()).catch(() => undefined);
      }
    };
  }, []);

  // A refused command means the popup already ended; the backend then closes this window.
  const send = useCallback(
    (action: (id: string) => Promise<unknown>) => {
      if (id !== undefined) action(id).catch(() => undefined);
    },
    [id],
  );

  // Only the window's shape follows. If the backend refuses, the window keeps its whole area:
  // the panel still works, only its empty corner keeps taking clicks.
  const settle = useCallback((settled: boolean) => {
    api.popupSettled(settled).catch(() => undefined);
  }, []);

  const hold = usePopupHold(send);
  const holdByPointer = useCallback((held: boolean) => hold('pointer', held), [hold]);
  const holdByVoice = useCallback((held: boolean) => hold('voice', held), [hold]);

  if (view === null) return null;
  return (
    <PopupVie view={view} closing={closing} onSettled={settle} onSpeaking={holdByVoice}>
      <Popup
        key={view.id}
        view={view}
        onOpen={() => send(api.popupOpen)}
        onGo={() => api.popupGo(view.id)}
        onClose={() => send(api.popupClose)}
        onHold={holdByPointer}
      />
    </PopupVie>
  );
}

const container = document.getElementById('root');
if (!container) throw new Error('Klauvie: #root element is missing from popup.html');

createRoot(container).render(
  <StrictMode>
    <PopupApp />
  </StrictMode>,
);
