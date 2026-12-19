const scope = self.registration.scope;
const cachePrefix = `storycraft:${scope}:`;
const cacheName = cachePrefix + version;
const shellUrls = shell.map(path => new URL(path, scope).href);
const indexUrl = new URL("index.html", scope).href;

self.addEventListener("install", event => {
  event.waitUntil(caches.open(cacheName).then(cache =>
    cache.addAll(shellUrls.map(url => new Request(url, { cache: "reload" })))
  ));
});

self.addEventListener("activate", event => {
  event.waitUntil(caches.keys().then(keys => Promise.all(
    keys.filter(key => key.startsWith(cachePrefix) && key !== cacheName).map(key => caches.delete(key))
  )));
});

self.addEventListener("fetch", event => {
  if (event.request.method !== "GET") return;
  const url = event.request.url;
  const cacheUrl = event.request.mode === "navigate" && (url === scope || url === indexUrl)
    ? indexUrl
    : url;
  if (!shellUrls.includes(cacheUrl)) return;
  event.respondWith(caches.open(cacheName).then(async cache =>
    (await cache.match(cacheUrl)) ?? fetch(event.request)
  ));
});
