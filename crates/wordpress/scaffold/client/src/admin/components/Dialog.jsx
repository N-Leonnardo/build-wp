import { useEffect, useId, useRef } from 'react';

// Native dialog supplies focus containment, Escape, and an inert background. Restore the opener.
export default function Dialog({ title, children, onClose }) {
  const ref = useRef(null);
  const titleId = useId();
  useEffect(() => {
    const opener = document.activeElement;
    const dialog = ref.current;
    dialog.showModal();
    return () => { dialog.close(); opener?.focus(); };
  }, []);
  return <dialog ref={ref} className="adm-dialog" aria-labelledby={titleId} onCancel={(event) => { event.preventDefault(); onClose(); }}>
    <div className="adm-head"><h2 id={titleId}>{title}</h2><button type="button" onClick={onClose} aria-label="Close dialog">×</button></div>
    {children}
  </dialog>;
}