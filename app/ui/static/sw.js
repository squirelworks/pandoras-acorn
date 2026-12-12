// App-shell cache for the PWA. Disc files live in IndexedDB, not here.
const CACHE = "acorn-shell-v1";
const SHELL = ["./", "index.html", "style.css", "app.js", "acorn_core_bg.wasm", "manifest.webmanifest", "icon.svg"];
self.addEventListener("install", (e) => e.waitUntil(caches.open(CACHE).then((c) => c.addAll(SHELL))));
self.addEventListener("activate", (e) =>
  e.waitUntil(caches.keys().then((ks) => Promise.all(ks.filter((k) => k !== CACHE).map((k) => caches.delete(k))))),
);
self.addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  if (url.origin !== location.origin || url.pathname.includes("/tray/")) return;
  e.respondWith(caches.match(e.request).then((hit) => hit || fetch(e.request)));
});
