// Streaming form of uBlock Origin's trusted-replace-fetch-response, for rules that replace a plain
// text (YouTube: "adSlots" becomes "no_ads"). The original waits for the whole reply and only then
// hands it to the page; YouTube sends a video's data first and the rest of the page after it, so
// every video started late. Here the text is replaced while the bytes pass through: the same rule,
// the same first match only, without the wait. Rules with a regular expression or extra
// conditions still use the original (replaceFetchResponseFn).
// Appended after the scriptlets of a page, in the same function: the later declaration is used.
function trustedReplaceFetchResponse(...args) {
  const [pattern, replacement, propsToMatch] = args;
  const plain = args.length <= 3 && typeof pattern === 'string' && typeof replacement === 'string' &&
    pattern !== '' && pattern !== '*' && !/^\/.+\/[gimsu]*$/.test(pattern) && !replacement.includes('$') && !/[^\x20-\x7e]/.test(pattern);
  if (!plain) return replaceFetchResponseFn(true, ...args);
  const enc = new TextEncoder();
  const from = enc.encode(pattern), to = enc.encode(replacement), n = from.length;
  const needles = parsePropertiesToMatchFn(propsToMatch || '', 'url');
  // Index of the text in b, or -(start of an unfinished match at the end) - 2, or -1.
  const find = (b) => {
    for (let i = b.indexOf(from[0]); i !== -1; i = b.indexOf(from[0], i + 1)) {
      let k = 1;
      while (k < n && i + k < b.length && b[i + k] === from[k]) k++;
      if (k === n) return i;
      if (i + k === b.length) return -i - 2;
    }
    return -1;
  };
  const replacer = () => {
    let held = null, done = false;
    return new TransformStream({
      transform(chunk, ctl) {
        if (done) { ctl.enqueue(chunk); return; }
        let b = chunk;
        if (held) {
          b = new Uint8Array(held.length + chunk.length);
          b.set(held); b.set(chunk, held.length); held = null;
        }
        const at = find(b);
        if (at >= 0) {
          done = true;
          const out = new Uint8Array(b.length - n + to.length);
          out.set(b.subarray(0, at)); out.set(to, at); out.set(b.subarray(at + n), at + to.length);
          ctl.enqueue(out);
        } else if (at < -1) {
          const s = -at - 2;
          held = b.slice(s);
          if (s) ctl.enqueue(b.subarray(0, s));
        } else {
          ctl.enqueue(b);
        }
      },
      flush(ctl) { if (held) ctl.enqueue(held); },
    });
  };
  self.fetch = new Proxy(self.fetch, {
    apply(target, thisArg, fetchArgs) {
      const reply = Reflect.apply(target, thisArg, fetchArgs);
      if (needles.size !== 0 && matchObjectPropertiesFn(needles, collateFetchArgumentsFn(...fetchArgs)) === undefined) return reply;
      return reply.then((before) => {
        if (!before.body || before.bodyUsed) return before;
        try {
          const after = new Response(before.body.pipeThrough(replacer()), { status: before.status, statusText: before.statusText, headers: before.headers });
          Object.defineProperties(after, {
            ok: { value: before.ok }, redirected: { value: before.redirected }, type: { value: before.type }, url: { value: before.url },
          });
          // A cancelled request must fail as a native one does (AbortError, not a TypeError).
          const signal = (fetchArgs[1] && fetchArgs[1].signal) || (fetchArgs[0] && fetchArgs[0].signal);
          if (signal) {
            for (const m of ['text', 'json', 'arrayBuffer', 'blob']) {
              const read = after[m];
              Object.defineProperty(after, m, { configurable: true, value: () => Reflect.apply(read, after, []).catch((e) => { throw signal.aborted ? signal.reason : e; }) });
            }
          }
          return after;
        } catch (e) { return before; }
      });
    },
  });
}
