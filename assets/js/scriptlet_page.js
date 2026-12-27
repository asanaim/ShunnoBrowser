(function () {
try { if (!/^https?:/.test(self.origin) || new URL(self.origin).hostname !== __HOST__) return; } catch (e) { return; }
__CODE__
})();
