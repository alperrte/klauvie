import '../styles/fonts';
import '../styles/index.css';
import '../styles/popup.css';

import { StrictMode, useCallback, useEffect } from 'react';
import { createRoot } from 'react-dom/client';

import { api } from '../api/client';
import { LANGUAGE_STORAGE_KEY, loadLanguagePreference } from '../i18n';
import { Popup } from './Popup';
import { usePopup } from './usePopup';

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

  const receipt = view?.receipt;
  // A refused command means the popup already ended; the backend then closes this window.
  const send = useCallback(
    (action: (receipt: string) => Promise<unknown>) => {
      if (receipt !== undefined) action(receipt).catch(() => undefined);
    },
    [receipt],
  );

  if (view === null) return null;
  return (
    <Popup
      key={view.receipt}
      view={view}
      onOpen={() => send(api.popupOpen)}
      onClose={() => send(api.popupClose)}
      onHold={(held) => send((current) => api.popupHold(current, held))}
    />
  );
}

const container = document.getElementById('root');
if (!container) throw new Error('Klauvie: #root element is missing from popup.html');

createRoot(container).render(
  <StrictMode>
    <PopupApp />
  </StrictMode>,
);
