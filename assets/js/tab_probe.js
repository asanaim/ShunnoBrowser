(() => {
  const out = { keep: false, origin: location.origin, x: scrollX, y: scrollY, session: [], at: 0, len: 0 };
  try {
    // Typed text still in its field. A search box is not a loss.
    const search = e => e.type === 'search' || /^(q|query|search|search_query)$/i.test(e.name || '') || !!e.closest('[role="search"]');
    const own = w => (w && w["__SHUNNO_PAGE_KEY__"] ? w["__SHUNNO_PAGE_KEY__"]("__SHUNNO_PAGE_WORD__", 'Typed') : null) || [];
    const typed = d => own(d.defaultView).some(e =>
      e.isConnected && !search(e) && ('value' in e ? !!e.value && e.value !== e.defaultValue : !!e.textContent.trim()));
    const busy = d => typed(d) || !!d.pictureInPictureElement || [...d.querySelectorAll('video,audio')].some(m => m.srcObject);
    out.keep = busy(document) || !!(window.documentPictureInPicture && documentPictureInPicture.window);
    // The user was last in a frame: one of another site cannot be looked into, so it counts as typed in.
    const a = document.activeElement;
    if (a && /^I?FRAME$/.test(a.tagName)) out.keep = out.keep || !a.contentDocument || busy(a.contentDocument);
    for (let i = 0; i < sessionStorage.length; i++) { const k = sessionStorage.key(i); out.session.push([k, sessionStorage.getItem(k)]); }
    const v = [...document.querySelectorAll('video')].sort((p, q) => q.clientWidth * q.clientHeight - p.clientWidth * p.clientHeight)[0];
    if (v && isFinite(v.duration) && v.currentTime > 1 && !v.ended) { out.at = v.currentTime; out.len = v.duration; }
  } catch (e) { out.keep = true; }
  return JSON.stringify(out);
})()
