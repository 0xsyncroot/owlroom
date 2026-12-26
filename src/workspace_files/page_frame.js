// Runs first in a web page of a project that is shown in the app.
(() => {
  // A page without an origin has no storage, and many expect one.
  for (const name of ["localStorage", "sessionStorage"]) {
    try {
      if (window[name]) continue;
    } catch {
      // Below.
    }
    const kept = new Map();
    const storage = {
      get length() {
        return kept.size;
      },
      key: (at) => [...kept.keys()][at] ?? null,
      getItem: (key) => kept.get(String(key)) ?? null,
      setItem: (key, value) => void kept.set(String(key), String(value)),
      removeItem: (key) => void kept.delete(String(key)),
      clear: () => kept.clear(),
    };
    Object.defineProperty(window, name, { value: storage });
  }
  // Other sites open in the browser, after the app has asked.
  if (parent === window) return; // It is in the browser already.
  addEventListener("click", (event) => {
    const link = event.target instanceof Element && event.target.closest("a[href]");
    if (!link || event.defaultPrevented || !/^https?:$/.test(link.protocol)) return;
    if (link.host === location.host) return;
    event.preventDefault();
    parent.postMessage({ type: "owlroom-page-link", url: link.href }, "*");
  });
})();
