function (a) {
  if (window !== top || !a || location.origin !== a.origin) return;
  try { if (!sessionStorage.length) for (const [k, v] of a.session) sessionStorage.setItem(k, v); } catch (e) {}
  let mine = false;
  ['wheel', 'keydown', 'pointerdown', 'touchstart'].forEach(t => addEventListener(t, () => { mine = true; }, { once: true, capture: true, passive: true }));
  const until = Date.now() + 15000;
  let scrolled = !(a.x || a.y), placed = !a.at;
  const step = () => {
    // Pages build themselves late: try until it fits, and stop as soon as the user acts.
    if (!scrolled && !mine && document.body) {
      scrollTo({ left: a.x, top: a.y, behavior: 'instant' });
      scrolled = document.readyState === 'complete' && Math.abs(scrollY - a.y) < 4;
    }
    if (!placed) {
      const v = [...document.querySelectorAll('video')].find(v => v.readyState >= 1 && Math.abs(v.duration - a.len) < 1.5);
      if (v) { placed = true; if (v.currentTime < a.at) v.currentTime = a.at; v.pause();
        // A player that starts by itself: opening the tab again is not a request to play.
        v.addEventListener('playing', () => { if (!mine && Date.now() < until) v.pause(); }); }
    }
    if ((!scrolled && !mine || !placed) && Date.now() < until) setTimeout(step, 120);
  };
  setTimeout(step, 0);
}
