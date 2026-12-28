// The lists' hiding rules in a page's frames, which Shunno's page script leaves alone. Run by the
// host in the frame: hide(rules) puts them in force, names() says which classes and ids there are.
({
  hide: function (rules) {
    try {
      var sheet = new CSSStyleSheet();
      rules.forEach(function (r) { try { sheet.insertRule(r, sheet.cssRules.length); } catch (e) {} });
      document.adoptedStyleSheets = document.adoptedStyleSheets.concat(sheet);
    } catch (e) {}
  },
  names: function () {
    var classes = new Set(), ids = new Set();
    function add(set, name) { if (name && name.length <= 120 && set.size < 2000) set.add(name); }
    document.querySelectorAll('[class],[id]').forEach(function (e) {
      e.classList.forEach(function (c) { add(classes, c); });
      add(ids, e.getAttribute('id'));
    });
    return [Array.from(classes), Array.from(ids)];
  }
})
