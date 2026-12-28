(function () {
  // $csp rules of the filter lists: Brave adds a header to the page's answer, which WebView2 does not
  // let its host change. A policy in the page's head is the same, for all that comes after it.
  // ("sandbox" is not possible there; what it is used for in the lists, windows that open by
  // themselves, Shunno asks about anyway.)
  var list = __POLICIES__;
  if (location.href.split('#')[0] !== __URL__) return;
  function add() {
    var head = document.head;
    if (!head) return false;
    list.forEach(function (text) {
      var m = document.createElement('meta');
      m.httpEquiv = 'Content-Security-Policy';
      m.content = text;
      head.prepend(m);
      m.remove(); // it stays in force
    });
    return true;
  }
  if (add()) return;
  var watch = new MutationObserver(function () { if (add()) watch.disconnect(); });
  watch.observe(document, { childList: true, subtree: true });
})();
